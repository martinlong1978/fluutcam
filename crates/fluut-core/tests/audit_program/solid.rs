// SPDX-License-Identifier: MIT OR Apache-2.0

//! An upright cylinder, a part of a tool, against fixtures of known shape.

use crate::gcode::Move;

#[derive(Clone, Debug)]
pub enum Body {
    /// Corners; with `turns` it turns about X with A.
    Block {
        min: [f64; 3],
        max: [f64; 3],
        turns: bool,
    },
    /// About the X axis, from radius `r.0` at `x.0` to `r.1` at `x.1`.
    Round { x: (f64, f64), r: (f64, f64) },
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub kind: &'static str,
    pub body: Body,
}

impl Fix {
    /// How deep a cylinder of radius `r`, from `from` to `to` above the tip
    /// at `p` (X, Y, Z and A), is in the fixture: how far it would have to
    /// be smaller, or higher, to be clear. Not above 0 when it is clear.
    pub fn depth(&self, p: [f64; 4], r: f64, from: f64, to: f64) -> f64 {
        let (lo, hi) = (p[2] + from, p[2] + to);
        match &self.body {
            Body::Block { min, max, turns } => {
                let (s, c) = libm::sincos(if *turns { p[3].to_radians() } else { 0.0 });
                let at = |y: f64, z: f64| [y * c - z * s, y * s + z * c];
                let q = [
                    at(min[1], min[2]),
                    at(max[1], min[2]),
                    at(max[1], max[2]),
                    at(min[1], max[2]),
                ];
                // The Y range of the cross section between `lo` and `hi`.
                let (mut y, mut top) = ((f64::INFINITY, f64::NEG_INFINITY), f64::NEG_INFINITY);
                for i in 0..4 {
                    let (a, b) = (q[i], q[(i + 1) % 4]);
                    let d = b[1] - a[1];
                    let mut t = (0.0_f64, 1.0_f64);
                    if d.abs() < 1e-12 {
                        if a[1] < lo || a[1] > hi {
                            continue;
                        }
                    } else {
                        let (u, v) = ((lo - a[1]) / d, (hi - a[1]) / d);
                        t = (t.0.max(u.min(v)), t.1.min(u.max(v)));
                        if t.0 > t.1 {
                            continue;
                        }
                    }
                    for t in [t.0, t.1] {
                        let v = a[0] + (b[0] - a[0]) * t;
                        y = (y.0.min(v), y.1.max(v));
                        top = top.max(a[1] + d * t);
                    }
                }
                if y.0 > y.1 {
                    return f64::NEG_INFINITY;
                }
                let dx = (min[0] - p[0]).max(p[0] - max[0]).max(0.0);
                let dy = (y.0 - p[1]).max(p[1] - y.1).max(0.0);
                (r - libm::hypot(dx, dy)).min(top - lo)
            }
            Body::Round { x, r: fr } => {
                let (a, b) = (x.0.max(p[0] - r), x.1.min(p[0] + r));
                if a >= b {
                    return f64::NEG_INFINITY;
                }
                let mut deep = f64::NEG_INFINITY;
                for i in 0..=64 {
                    let at = a + (b - a) * f64::from(i) / 64.0;
                    let half = (r * r - (at - p[0]) * (at - p[0])).max(0.0).sqrt();
                    let dy = (p[1].abs() - half).max(0.0);
                    let dz = lo.max(-hi).max(0.0);
                    let own = fr.0 + (fr.1 - fr.0) * (at - x.0) / (x.1 - x.0);
                    deep = deep.max(own - libm::hypot(dy, dz));
                }
                deep.min(b - a)
            }
        }
    }

    /// The largest distance from the X axis.
    pub fn far(&self) -> f64 {
        match &self.body {
            Body::Block { min, max, .. } => {
                let m = |i: usize| min[i].abs().max(max[i].abs());
                libm::hypot(m(1), m(2))
            }
            Body::Round { r, .. } => r.0.max(r.1),
        }
    }

    /// Whether the part of the tool can meet the fixture on the move at all.
    pub fn near(&self, m: &Move, r: f64, from: f64) -> bool {
        let (x, y, top) = match &self.body {
            Body::Block { min, max, turns } if !turns => {
                ((min[0], max[0]), (min[1], max[1]), max[2])
            }
            Body::Block { min, max, .. } => {
                ((min[0], max[0]), (-self.far(), self.far()), self.far())
            }
            Body::Round { x, .. } => (*x, (-self.far(), self.far()), self.far()),
        };
        let clear = |i: usize, s: (f64, f64)| {
            m.a[i].max(m.b[i]) + r <= s.0 || m.a[i].min(m.b[i]) - r >= s.1
        };
        !(clear(0, x) || clear(1, y) || m.a[2].min(m.b[2]) + from >= top)
    }
}
