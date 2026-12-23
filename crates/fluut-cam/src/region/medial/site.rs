// SPDX-License-Identifier: MIT OR Apache-2.0

//! Sites of the medial axis, their bisectors and the points equidistant
//! from three of them (CH-17).
//!
//! There are two kinds of site. A line has a unit direction and a length;
//! the region lies on its left. A circle has a centre, a radius (0 for a
//! reflex vertex), a start angle and a signed sweep: the region is inside
//! the circle when the sweep is positive (the boundary turns left) and
//! outside when it is negative. Each site has a parameter, the arc length
//! along a line or the angle turned along a circle, from 0 to [`Geom::len`].
//! The points whose foot lies within that range are the site's *cone*.

use fluut_geom::{Point2, Vec2};
use std::f64::consts::TAU;

/// How far beside a cone, as a fraction of its distance, a point still
/// counts as in it. The distance to the end of the site then differs from
/// the distance to its line or circle by a rounding error only. The
/// boundary may turn by half of this at a joint that is taken as tangent.
pub(super) const ASIDE: f64 = 2e-9;

/// The geometry of a site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Geom {
    /// From `a` along the unit direction `t` for `len`.
    Line { a: Point2, t: Vec2, len: f64 },
    /// Centre `c`, radius `r`, from angle `start` through the signed
    /// `sweep`.
    Circle {
        c: Point2,
        r: f64,
        start: f64,
        sweep: f64,
    },
}

/// The unit vector at `angle`.
pub fn dir(angle: f64) -> Vec2 {
    let (s, c) = libm::sincos(angle);
    Vec2::new(c, s)
}

fn left(v: Vec2) -> Vec2 {
    Vec2::new(-v.y(), v.x())
}

fn angle_of(v: Vec2) -> f64 {
    libm::atan2(v.y(), v.x())
}

impl Geom {
    /// Length of the parameter range.
    pub fn len(&self) -> f64 {
        match *self {
            Geom::Line { len, .. } => len,
            Geom::Circle { sweep, .. } => sweep.abs(),
        }
    }

    /// −1 when the region is inside the circle, +1 when outside (and for
    /// lines, where it is not used).
    pub fn side(&self) -> f64 {
        match *self {
            Geom::Circle { sweep, .. } if sweep > 0.0 => -1.0,
            _ => 1.0,
        }
    }

    /// Whether this is an arc with the region inside its circle.
    pub fn is_concave(&self) -> bool {
        matches!(*self, Geom::Circle { r, sweep, .. } if sweep > 0.0 && r > 0.0)
    }

    fn angle(&self, u: f64) -> f64 {
        match *self {
            Geom::Circle { start, sweep, .. } => start + u * sweep.signum(),
            Geom::Line { .. } => 0.0,
        }
    }

    /// The boundary point at parameter `u`.
    pub fn foot(&self, u: f64) -> Point2 {
        match *self {
            Geom::Line { a, t, .. } => a + t * u,
            Geom::Circle { c, r, .. } => c + dir(self.angle(u)) * r,
        }
    }

    /// The unit normal at parameter `u`, into the region.
    pub fn normal(&self, u: f64) -> Vec2 {
        match *self {
            Geom::Line { t, .. } => left(t),
            Geom::Circle { .. } => dir(self.angle(u)) * self.side(),
        }
    }

    /// Signed distance from the supporting line or circle, positive on the
    /// region side.
    pub fn dist(&self, p: Point2) -> f64 {
        match *self {
            Geom::Line { a, t, .. } => (p - a).dot(left(t)),
            Geom::Circle { c, r, .. } => self.side() * (p.distance(c) - r),
        }
    }

    /// Parameter of the foot of `p` on the supporting line or circle. For a
    /// circle the angle is taken in the range centred on the arc, so points
    /// just before the start give small negative values.
    pub fn param(&self, p: Point2) -> f64 {
        match *self {
            Geom::Line { a, t, .. } => (p - a).dot(t),
            Geom::Circle {
                c, start, sweep, ..
            } => {
                let d = ((angle_of(p - c) - start) * sweep.signum()).rem_euclid(TAU);
                let len = sweep.abs();
                if d > len + 0.5 * (TAU - len) {
                    d - TAU
                } else {
                    d
                }
            }
        }
    }

    /// The largest distance from `p` to the part of the site between the
    /// parameters `u0` and `u1`.
    pub fn farthest(&self, p: Point2, u0: f64, u1: f64) -> f64 {
        let ends = p.distance(self.foot(u0)).max(p.distance(self.foot(u1)));
        if let Geom::Circle { c, r, .. } = *self {
            // The point of the circle beyond its centre.
            let u = self.param(c + (c - p));
            if u > u0 && u < u1 {
                return p.distance(c) + r;
            }
        }
        ends
    }

    /// Parameter tolerance at `p` for a distance tolerance `tol`.
    pub fn ptol(&self, p: Point2, tol: f64) -> f64 {
        match *self {
            Geom::Line { .. } => tol,
            Geom::Circle { c, .. } => tol / p.distance(c).max(tol),
        }
    }

    /// How far outside the parameter range the foot of `p` may be for `p`
    /// to count as in the cone.
    pub fn slack(&self, p: Point2, tol: f64) -> f64 {
        let aside = match *self {
            Geom::Line { .. } => ASIDE * self.dist(p).abs(),
            // Close to a circle this is a small part of its radius.
            Geom::Circle { c, .. } => {
                let d = self.dist(p).abs();
                ASIDE * d / d.max(p.distance(c)).max(f64::MIN_POSITIVE)
            }
        };
        self.ptol(p, tol) + aside
    }

    /// A lower bound of the distance from `p` to the site: exact for
    /// lines, the distance to the whole circle for arcs.
    pub fn distance_lb(&self, p: Point2) -> f64 {
        match *self {
            Geom::Line { a, t, len } => {
                let u = (p - a).dot(t).clamp(0.0, len);
                p.distance(a + t * u)
            }
            Geom::Circle { c, r, .. } => (p.distance(c) - r).abs(),
        }
    }

    /// Distance from `p` when its foot lies in the cone (within `tol`) and
    /// `p` is on the region side; `None` otherwise. At the centre of a
    /// concave arc every point of the arc is a foot.
    pub fn cone_dist(&self, p: Point2, tol: f64) -> Option<f64> {
        if let Geom::Circle { c, r, .. } = *self
            && p.distance(c) <= tol
        {
            return if self.is_concave() || r == 0.0 {
                Some(r)
            } else {
                None
            };
        }
        let u = self.param(p);
        let pt = self.slack(p, tol);
        if u < -pt || u > self.len() + pt {
            return None;
        }
        let d = self.dist(p);
        (d >= -tol).then_some(d)
    }

    /// The point whose foot on this site is at parameter `u` and which is
    /// as far from `other` (signed) as from this site, and that distance.
    /// `None` when there is no such point at a distance of at least
    /// `−tol`.
    pub fn bisector_at(&self, other: &Geom, u: f64, tol: f64) -> Option<(Point2, f64)> {
        let f = self.foot(u);
        let n = self.normal(u);
        let rho = match *other {
            Geom::Line { a, t, .. } => {
                let nl = left(t);
                // 1 − n · nl for unit vectors, without cancellation.
                let dn = n - nl;
                let den = 0.5 * dn.dot(dn);
                if den <= 1e-30 {
                    return None;
                }
                (f - a).dot(nl) / den
            }
            Geom::Circle { c, r, .. } => {
                let s = other.side();
                let w = f - c;
                let wl = w.length();
                // w · n − r s. When f is near the circle and n runs through
                // its centre, the same r − |w| must be in it as in ρ: the
                // rounding errors then cancel.
                let m = s * w.dot(n);
                let den = if m > 0.0 {
                    2.0 * s * ((wl - r) - w.perp_dot(n).powi(2) / (wl + m))
                } else {
                    2.0 * (f - (c + n * (r * s))).dot(n)
                };
                if den.abs() <= 1e-300 {
                    return None;
                }
                let rho = (r - wl) * (r + wl) / den;
                if r + s * rho < -tol {
                    return None;
                }
                rho
            }
        };
        if !rho.is_finite() || rho < -tol {
            return None;
        }
        Some((f + n * rho, rho))
    }
}

/// The point near `p` at the same distance from `l` and `r`, found by
/// moving `p` across their bisector, and that distance.
pub(super) fn onto_bisector(l: &Geom, r: &Geom, p: Point2) -> (Point2, f64) {
    let mut p = p;
    // The chord of an edge near the centre of an arc can be far from the
    // edge. Two or three steps are enough elsewhere.
    for _ in 0..12 {
        let (gl, gr) = (gradient(l, p), gradient(r, p));
        let g = gl - gr;
        let g2 = g.dot(g);
        // With both feet on one spot every point near p will do.
        if g2 < 1e-14 {
            break;
        }
        let off = r.dist(p) - l.dist(p);
        p = p + g * (off / g2);
        if off.abs() <= 1e-15 * r.dist(p).abs() {
            break;
        }
    }
    (p, r.dist(p).min(l.dist(p)))
}

/// Whether, at the point `p` as far from `l`, `r` and `c`, the distance to
/// `c` grows faster than the other two along the bisector of `l` and `r`,
/// in the direction in which the parameter on `r` grows.
pub(super) fn moves_away(l: &Geom, r: &Geom, c: &Geom, p: Point2) -> bool {
    let (gl, gr) = (gradient(l, p), gradient(r, p));
    let s = left(gl - gr);
    // The gradient is the normal of the boundary at the foot, which lies on
    // the left of its direction.
    let forward = -s.dot(left(gr));
    (gradient(c, p) - gr).dot(s) * forward > 0.0
}

/// The gradient of [`Geom::dist`]: the unit vector away from the foot of
/// `p`, or zero at the centre of a circle.
fn gradient(g: &Geom, p: Point2) -> Vec2 {
    match *g {
        Geom::Line { t, .. } => left(t),
        Geom::Circle { c, .. } => {
            let w = p - c;
            let l = w.length();
            if l == 0.0 { w } else { w * (g.side() / l) }
        }
    }
}

/// One site equation in coordinates (x, y, z), x and y relative to an
/// origin and z = ρ + a constant:
/// `quad · (x² + y² − z²) + g · (x, y, z) + h = 0`, where `quad` is 0 for
/// lines. Every equation is scaled to coefficients of about 1, so a circle
/// of large radius goes over into a line.
#[derive(Clone, Copy, Debug)]
struct Eq3 {
    quad: f64,
    g: [f64; 3],
    h: f64,
}

fn equation(s: &Geom, o: Point2, z0: f64) -> Eq3 {
    match *s {
        Geom::Line { a, t, .. } => {
            // n · (X − a) − ρ = 0
            let n = left(t);
            Eq3 {
                quad: 0.0,
                g: [n.x(), n.y(), -1.0],
                h: z0 - (a - o).dot(n),
            }
        }
        Geom::Circle { c, r, .. } => {
            // |X − c|² − (ρ + r s)² = 0
            let w = c - o;
            let d = r * s.side() - z0;
            let l = w.length();
            let big = l.max(d.abs());
            let k = if big > 0.0 { 0.5 / big } else { 1.0 };
            Eq3 {
                quad: k,
                g: [-2.0 * k * w.x(), -2.0 * k * w.y(), -2.0 * k * d],
                // (l − d)(l + d) loses less than l² − d².
                h: k * (l - d) * (l + d),
            }
        }
    }
}

fn dot3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross3(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// The Lorentz form x² + y² − ρ² of the circle equations.
fn quad3(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] - a[2] * b[2]
}

/// Solves `m · x = b` by Gaussian elimination with partial pivoting;
/// `None` when `m` is singular relative to its size.
pub(crate) fn solve3(mut m: [[f64; 3]; 3], mut b: [f64; 3]) -> Option<[f64; 3]> {
    let scale = m
        .iter()
        .flat_map(|r| r.iter())
        .fold(0.0f64, |a, &v| a.max(v.abs()));
    if scale == 0.0 {
        return None;
    }
    for col in 0..3 {
        let piv = (col..3)
            .max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))
            .unwrap_or(col);
        if m[piv][col].abs() <= 1e-13 * scale {
            return None;
        }
        m.swap(col, piv);
        b.swap(col, piv);
        let pivot = m[col];
        for row in col + 1..3 {
            let f = m[row][col] / pivot[col];
            for (v, p) in m[row].iter_mut().zip(pivot).skip(col) {
                *v -= f * p;
            }
            b[row] -= f * b[col];
        }
    }
    let mut x = [0.0; 3];
    for row in (0..3).rev() {
        let mut v = b[row];
        for k in row + 1..3 {
            v -= m[row][k] * x[k];
        }
        x[row] = v / m[row][row];
    }
    Some(x)
}

/// Points at equal signed distance ρ ≥ −`tol` from three sites, treated as
/// whole lines and circles: up to two, polished, with residuals within
/// `tol`. Cones are not checked. `o` is a point near them.
pub fn equidistant(s: [&Geom; 3], o: Point2, tol: f64) -> Vec<(Point2, f64)> {
    equidistant_where(s, o, tol, |_, _| true)
}

/// [`equidistant`], polishing only the raw solutions that `keep` accepts.
pub fn equidistant_where(
    s: [&Geom; 3],
    o: Point2,
    tol: f64,
    keep: impl Fn(Point2, f64) -> bool,
) -> Vec<(Point2, f64)> {
    // Relative to the centre of the smallest circle and its signed radius
    // the equation of that circle is x² + y² = z². Two solutions close to
    // the centre, and so to each other, then keep all their digits. A
    // centre far away would lose digits instead.
    let small = s
        .iter()
        .filter_map(|g| match **g {
            Geom::Circle { c, r, .. } => Some((c, r, r * g.side())),
            Geom::Line { .. } => None,
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|c| c.0.distance(o) <= 1e10 * tol);
    let (origin, z0) = small.map_or((o, 0.0), |(c, _, rs)| (c, rs));
    let eqs = s.map(|g| equation(g, origin, z0));
    // The most curved circle gives the quadratic equation; it is taken out
    // of the others, which leaves them linear.
    let base = (0..3)
        .filter(|&i| eqs[i].quad > 0.0)
        .max_by(|&i, &j| eqs[i].quad.total_cmp(&eqs[j].quad).then(j.cmp(&i)));
    let rows: Vec<([f64; 3], f64)> = (0..3)
        .filter(|&i| base != Some(i))
        .map(|i| {
            let e = eqs[i];
            let Some(b) = base.map(|k| eqs[k]) else {
                return (e.g, -e.h);
            };
            let f = e.quad / b.quad;
            let g = [
                e.g[0] - f * b.g[0],
                e.g[1] - f * b.g[1],
                e.g[2] - f * b.g[2],
            ];
            (g, -(e.h - f * b.h))
        })
        .collect();
    let mut raw: Vec<[f64; 3]> = Vec::with_capacity(2);
    if let Some(e) = base.map(|k| eqs[k]) {
        let ((a0, b0), (a1, b1)) = (rows[0], rows[1]);
        let d = cross3(a0, a1);
        let dn = dot3(d, d).sqrt();
        if dn <= 1e-12 * (dot3(a0, a0) * dot3(a1, a1)).sqrt() {
            return Vec::new();
        }
        let d = [d[0] / dn, d[1] / dn, d[2] / dn];
        // The solution of the two linear equations nearest the origin.
        let Some(x0) = solve3([a0, a1, d], [b0, b1, 0.0]) else {
            return Vec::new();
        };
        let qa = e.quad * quad3(d, d);
        let qb = 2.0 * e.quad * quad3(x0, d) + dot3(e.g, d);
        let qc = e.quad * quad3(x0, x0) + dot3(e.g, x0) + e.h;
        let mut ts = Vec::with_capacity(2);
        // Terms of this size are rounding errors.
        let tiny = 1e-12 * (qb.abs() + (qa * qc).abs().sqrt());
        if qa.abs() * dot3(x0, x0).sqrt().max(1e3 * tol) <= tiny {
            if qb != 0.0 {
                ts.push(-qc / qb);
            }
        } else {
            let mut disc = qb * qb - 4.0 * qa * qc;
            // A double root within the rounding errors of the equations.
            if disc < 0.0
                && disc >= -1e-8 * (qb * qb + (4.0 * qa * qc).abs()) - (e.quad * tol).powi(2)
            {
                disc = 0.0;
            }
            if disc >= 0.0 {
                let q = -0.5 * (qb + disc.sqrt().copysign(qb));
                if q != 0.0 {
                    ts.push(q / qa);
                    ts.push(qc / q);
                } else {
                    ts.push(0.0);
                }
            }
        }
        for t in ts {
            raw.push([x0[0] + t * d[0], x0[1] + t * d[1], x0[2] + t * d[2]]);
        }
    } else {
        let m = [rows[0].0, rows[1].0, rows[2].0];
        raw.extend(solve3(m, [rows[0].1, rows[1].1, rows[2].1]));
    }
    let mut out: Vec<(Point2, f64)> = Vec::with_capacity(2);
    for x in raw {
        let p = Point2::new(origin.x() + x[0], origin.y() + x[1]);
        let rho = x[2] - z0;
        if !keep(p, rho) {
            continue;
        }
        let (p, rho) = polish(s, p, rho, 1e-5 * tol);
        if !(rho.is_finite() && p.x().is_finite() && p.y().is_finite()) || rho < -tol {
            continue;
        }
        if s.iter().any(|g| (g.dist(p) - rho).abs() > tol) {
            continue;
        }
        if out.iter().any(|q| q.0.distance(p) <= tol) {
            continue;
        }
        out.push((p, rho));
    }
    out
}

/// Newton steps on `dist_i(p) = ρ` until the distances agree within
/// `enough`; keeps the best point found.
fn polish(s: [&Geom; 3], p: Point2, rho: f64, enough: f64) -> (Point2, f64) {
    let resid = |p: Point2, rho: f64| -> f64 {
        s.iter()
            .map(|g| (g.dist(p) - rho).abs())
            .fold(0.0, f64::max)
    };
    let mut best = (p, rho);
    let mut best_r = resid(p, rho);
    let (mut p, mut rho) = (p, rho);
    for _ in 0..3 {
        if best_r <= enough {
            break;
        }
        let mut m = [[0.0; 3]; 3];
        let mut b = [0.0; 3];
        for (i, g) in s.iter().enumerate() {
            let grad = match **g {
                Geom::Line { t, .. } => left(t),
                Geom::Circle { c, .. } => {
                    let w = p - c;
                    let l = w.length();
                    if l == 0.0 {
                        return best;
                    }
                    w * (g.side() / l)
                }
            };
            m[i] = [grad.x(), grad.y(), -1.0];
            b[i] = -(g.dist(p) - rho);
        }
        let Some(dx) = solve3(m, b) else {
            break;
        };
        p = Point2::new(p.x() + dx[0], p.y() + dx[1]);
        rho += dx[2];
        let r = resid(p, rho);
        if r < best_r {
            best = (p, rho);
            best_r = r;
        } else {
            break;
        }
    }
    best
}
