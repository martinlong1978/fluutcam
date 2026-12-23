// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts made of upright prisms with convex outlines at any angle, for
//! which how far an upright tool is inside the part is a distance to
//! polygons: a check that shares nothing with the regions, the drops and the
//! outlines of the crate.

#![allow(dead_code)]

use super::blocks::{CLEAR, along};
use fluut_cam::Generated;
use fluut_cam::cutter::synth::{Builder, line};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_geom::{Frame, Point3, Surface};
use fluut_path::Motion;

/// A convex outline, counter-clockwise, from Z 0 up to `top`.
#[derive(Clone, Debug)]
pub struct Prism {
    pub outline: Vec<[f64; 2]>,
    pub top: f64,
}

impl Prism {
    pub fn new(outline: &[[f64; 2]], top: f64) -> Prism {
        let n = outline.len();
        for i in 0..n {
            let [a, b, c] = [0, 1, 2].map(|k| outline[(i + k) % n]);
            let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
            assert!(turn > 0.0, "not convex and counter-clockwise: {outline:?}");
        }
        Prism {
            outline: outline.to_vec(),
            top,
        }
    }

    /// The rectangle `w` × `d` about `c`, turned by `deg`.
    pub fn block(c: [f64; 2], w: f64, d: f64, deg: f64, top: f64) -> Prism {
        let (s, co) = libm::sincos(deg.to_radians());
        let at = |x: f64, y: f64| [c[0] + x * co - y * s, c[1] + x * s + y * co];
        let (w, d) = (0.5 * w, 0.5 * d);
        Prism::new(&[at(-w, -d), at(w, -d), at(w, d), at(-w, d)], top)
    }

    /// The distance from `(x, y)` to the outline, below 0 inside.
    pub fn distance(&self, x: f64, y: f64) -> f64 {
        let n = self.outline.len();
        let mut inside = f64::NEG_INFINITY;
        let mut near = f64::INFINITY;
        for i in 0..n {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let l = libm::hypot(dx, dy);
            let (px, py) = (x - a[0], y - a[1]);
            // Right of the edge: outside.
            inside = inside.max((dy * px - dx * py) / l);
            let t = ((px * dx + py * dy) / (l * l)).clamp(0.0, 1.0);
            near = near.min(libm::hypot(px - t * dx, py - t * dy));
        }
        if inside <= 0.0 { inside } else { near }
    }

    /// Points about `step` apart round the outline moved out by `r`.
    pub fn round(&self, r: f64, step: f64) -> Vec<[f64; 2]> {
        let n = self.outline.len();
        let normal = |i: usize| {
            let (a, b) = (self.outline[i % n], self.outline[(i + 1) % n]);
            let l = libm::hypot(b[0] - a[0], b[1] - a[1]);
            [(b[1] - a[1]) / l, (a[0] - b[0]) / l]
        };
        let mut out = Vec::new();
        for i in 0..n {
            let (a, b) = (self.outline[i], self.outline[(i + 1) % n]);
            let (u, v) = (normal(i), normal(i + 1));
            let k = (libm::hypot(b[0] - a[0], b[1] - a[1]) / step).ceil();
            out.extend((0..k as usize).map(|j| {
                let t = j as f64 / k;
                [0, 1].map(|c| a[c] + t * (b[c] - a[c]) + r * u[c])
            }));
            let turn = libm::atan2(u[0] * v[1] - u[1] * v[0], u[0] * v[0] + u[1] * v[1]);
            let k = (r * turn / step).ceil();
            out.extend((0..k as usize).map(|j| {
                let (s, co) = libm::sincos(turn * j as f64 / k);
                [
                    b[0] + r * (u[0] * co - u[1] * s),
                    b[1] + r * (u[0] * s + u[1] * co),
                ]
            }));
        }
        out
    }

    fn body(&self, id: &str) -> SetupBody {
        let n = self.outline.len();
        let at = |i: usize, z: f64| Point3::new(self.outline[i % n][0], self.outline[i % n][1], z);
        let mut b = Builder::new(id);
        let mut edge = |p: Point3, q: Point3| {
            let (c, r) = line(p, q).unwrap();
            b.edge(Some(c), r, p)
        };
        let low: Vec<u32> = (0..n).map(|i| edge(at(i, 0.0), at(i + 1, 0.0))).collect();
        let high: Vec<u32> = (0..n)
            .map(|i| edge(at(i, self.top), at(i + 1, self.top)))
            .collect();
        let up: Vec<u32> = (0..n).map(|i| edge(at(i, 0.0), at(i, self.top))).collect();
        let mut face = |pts: [Point3; 3], l: Vec<(u32, bool)>| {
            let f = Frame::new(
                pts[0],
                (pts[1] - pts[0]).cross(pts[2] - pts[1]),
                pts[1] - pts[0],
            )
            .unwrap();
            b.face(Surface::plane(f), true, &[l]);
        };
        face(
            [at(2, 0.0), at(1, 0.0), at(0, 0.0)],
            (0..n).rev().map(|i| (low[i], false)).collect(),
        );
        face(
            [at(0, self.top), at(1, self.top), at(2, self.top)],
            high.iter().map(|&e| (e, true)).collect(),
        );
        for i in 0..n {
            let j = (i + 1) % n;
            face(
                [at(i, 0.0), at(j, 0.0), at(j, self.top)],
                vec![
                    (low[i], true),
                    (up[j], true),
                    (high[i], false),
                    (up[i], false),
                ],
            );
        }
        SetupBody {
            id: id.into(),
            geom: BodyGeom::Brep(b.build()),
        }
    }
}

/// A part of prisms; body `b-<i>` is prism `i`.
#[derive(Clone, Debug)]
pub struct Prisms(pub Vec<Prism>);

impl Prisms {
    /// Whether two of the prisms are `w` apart, to within `by`.
    pub fn slot(&self, w: f64, by: f64) -> bool {
        let to = |a: &Prism, b: &Prism| {
            (a.outline.iter())
                .map(|p| b.distance(p[0], p[1]))
                .fold(f64::INFINITY, f64::min)
        };
        self.0
            .iter()
            .enumerate()
            .any(|(i, a)| (self.0[..i].iter()).any(|b| (to(a, b).min(to(b, a)) - w).abs() < by))
    }

    pub fn geometry(&self) -> SetupGeometry {
        SetupGeometry {
            bodies: (self.0.iter().enumerate())
                .map(|(i, p)| p.body(&format!("b-{i}")))
                .collect(),
        }
    }

    /// How far a tool of radius `r` with a corner radius `corner` and its tip
    /// at `p` goes into the walls sideways: over 0 when it does.
    pub fn depth(&self, p: Point3, r: f64, corner: f64) -> f64 {
        (self.0.iter())
            .filter(|b| b.top > p.z() + CLEAR)
            .map(|b| {
                // As wide as the tool is at the top of the wall.
                let h = (corner - (b.top - p.z())).max(0.0);
                r - corner + (corner * corner - h * h).sqrt() - b.distance(p.x(), p.y())
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The deepest that such a tool goes into the part along the moves of
    /// `res`, the motion it does so on, and where.
    pub fn deepest(&self, res: &Generated, r: f64, corner: f64) -> (f64, Option<(Motion, Point3)>) {
        let mut worst = (f64::NEG_INFINITY, None);
        along(res, |p, m| {
            let deep = self.depth(p, r, corner);
            if deep > worst.0 {
                worst = (deep, Some((m, p)));
            }
        });
        worst
    }
}
