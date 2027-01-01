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

    pub fn body(&self, id: &str) -> SetupBody {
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

/// The block (0, 0, 0) to (60, 45, 4), body `b-0`, with the convex outline
/// `ring` (counter-clockwise) raised out of its top by `h`, or sunk into it
/// where `h` is below 0. Face 5 is the top, whose hole the outline is; the
/// outline's first edge in the top starts `gap` late, as in a faulty file.
pub fn embossed(ring: &[[f64; 2]], h: f64, gap: f64) -> SetupGeometry {
    let mut b = Builder::new("b-0");
    let p = |v: [f64; 2], z: f64| Point3::new(v[0], v[1], z);
    let edge = |b: &mut Builder, p: Point3, q: Point3| {
        let (c, r) = line(p, q).unwrap();
        b.edge(Some(c), r, p)
    };
    let face = |b: &mut Builder, pts: [Point3; 3], loops: &[Vec<(u32, bool)>]| {
        let x = pts[1] - pts[0];
        let f = Frame::new(pts[0], x.cross(pts[2] - pts[1]), x).unwrap();
        b.face(Surface::plane(f), true, loops);
    };
    let out = [[0.0, 0.0], [60.0, 0.0], [60.0, 45.0], [0.0, 45.0]];
    let around = |b: &mut Builder, ring: &[[f64; 2]], z: f64| {
        let n = ring.len();
        (0..n)
            .map(|i| edge(b, p(ring[i], z), p(ring[(i + 1) % n], z)))
            .collect::<Vec<u32>>()
    };
    let low = around(&mut b, &out, 0.0);
    let top = around(&mut b, &out, 4.0);
    let up: Vec<u32> = (out.iter())
        .map(|&v| edge(&mut b, p(v, 0.0), p(v, 4.0)))
        .collect();
    let rev = |e: &[u32]| e.iter().rev().map(|&e| (e, false)).collect::<Vec<_>>();
    let fwd = |e: &[u32]| e.iter().map(|&e| (e, true)).collect::<Vec<_>>();
    face(
        &mut b,
        [p(out[2], 0.0), p(out[1], 0.0), p(out[0], 0.0)],
        &[rev(&low)],
    );
    for i in 0..4 {
        let j = (i + 1) % 4;
        face(
            &mut b,
            [p(out[i], 0.0), p(out[j], 0.0), p(out[j], 4.0)],
            &[vec![
                (low[i], true),
                (up[j], true),
                (top[i], false),
                (up[i], false),
            ]],
        );
    }
    let n = ring.len();
    let foot = around(&mut b, ring, 4.0);
    let mut hole = rev(&foot);
    if gap > 0.0 {
        let (a, c) = (p(ring[0], 4.0), p(ring[1], 4.0));
        let late = a + (c - a) * (gap / a.distance(c));
        hole[n - 1] = (edge(&mut b, late, c), false);
    }
    let flat = |z: f64| [p(ring[0], z), p(ring[1], z), p(ring[2], z)];
    face(&mut b, flat(4.0), &[fwd(&top), hole]);
    let cap = around(&mut b, ring, 4.0 + h);
    face(&mut b, flat(4.0 + h), &[fwd(&cap)]);
    let side: Vec<u32> = (ring.iter())
        .map(|&v| edge(&mut b, p(v, 4.0), p(v, 4.0 + h)))
        .collect();
    for i in 0..n {
        let j = (i + 1) % n;
        face(
            &mut b,
            [p(ring[i], 4.0), p(ring[j], 4.0), p(ring[j], 4.0 + h)],
            &[vec![
                (foot[i], true),
                (side[j], true),
                (cap[i], false),
                (side[i], false),
            ]],
        );
    }
    SetupGeometry {
        bodies: vec![SetupBody {
            id: "b-0".into(),
            geom: BodyGeom::Brep(b.build()),
        }],
    }
}

/// The block (0, 0, 0) to (`w`, `d`, …), body `b-s`, whose top rises along X
/// from `h` at `slope`.
pub fn sloped(w: f64, d: f64, h: f64, slope: f64) -> SetupBody {
    let mut b = Builder::new("b-s");
    let top = |x: f64| h + slope * x;
    let at = |x: f64, y: f64, up: bool| Point3::new(x, y, if up { top(x) } else { 0.0 });
    let xy = [[0.0, 0.0], [w, 0.0], [w, d], [0.0, d]];
    let edge = |b: &mut Builder, p: Point3, q: Point3| {
        let (c, r) = line(p, q).unwrap();
        b.edge(Some(c), r, p)
    };
    let ring = |b: &mut Builder, up: bool| {
        (0..4)
            .map(|i| {
                let (u, v) = (xy[i], xy[(i + 1) % 4]);
                edge(b, at(u[0], u[1], up), at(v[0], v[1], up))
            })
            .collect::<Vec<u32>>()
    };
    let (low, high) = (ring(&mut b, false), ring(&mut b, true));
    let up: Vec<u32> = (xy.iter())
        .map(|v| edge(&mut b, at(v[0], v[1], false), at(v[0], v[1], true)))
        .collect();
    let mut face = |p: [Point3; 3], l: Vec<(u32, bool)>| {
        let x = p[1] - p[0];
        let f = Frame::new(p[0], x.cross(p[2] - p[1]), x).unwrap();
        b.face(Surface::plane(f), true, &[l]);
    };
    let c = |i: usize, up: bool| at(xy[i][0], xy[i][1], up);
    face(
        [c(2, false), c(1, false), c(0, false)],
        low.iter().rev().map(|&e| (e, false)).collect(),
    );
    face(
        [c(0, true), c(1, true), c(2, true)],
        high.iter().map(|&e| (e, true)).collect(),
    );
    for i in 0..4 {
        let j = (i + 1) % 4;
        face(
            [c(i, false), c(j, false), c(j, true)],
            vec![
                (low[i], true),
                (up[j], true),
                (high[i], false),
                (up[i], false),
            ],
        );
    }
    SetupBody {
        id: "b-s".into(),
        geom: BodyGeom::Brep(b.build()),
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

    /// How far such a tool with its tip at `p` is in the part, up or
    /// sideways, whichever is the shorter way out: what a tool does to a bump
    /// lower than its corner radius. Over 0 when it is in the part.
    pub fn gouge(&self, p: Point3, r: f64, corner: f64) -> f64 {
        (self.0.iter())
            .map(|b| {
                let d = b.distance(p.x(), p.y());
                let e = (d - (r - corner)).max(0.0);
                if b.top <= p.z() || d >= r {
                    return b.top.min(p.z()) - p.z();
                }
                let under = corner - (corner * corner - e * e).max(0.0).sqrt();
                let up = b.top - p.z() - under;
                let h = (corner - (b.top - p.z())).max(0.0);
                up.min(r - corner + (corner * corner - h * h).max(0.0).sqrt() - d)
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// As [`Prisms::deepest`], by [`Prisms::gouge`].
    pub fn worst_gouge(
        &self,
        res: &Generated,
        r: f64,
        corner: f64,
    ) -> (f64, Option<(Motion, Point3)>) {
        let mut worst = (f64::NEG_INFINITY, None);
        along(res, |p, m| {
            let deep = self.gouge(p, r, corner);
            if deep > worst.0 {
                worst = (deep, Some((m, p)));
            }
        });
        worst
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

/// The cuts of a toolpath at one Z.
pub struct Cuts(Vec<(Point3, Point3)>);

impl Cuts {
    pub fn at(r: &Generated, z: f64) -> Cuts {
        Cuts(
            r.result
                .segments()
                .filter(|s| s.motion().is_some_and(|m| m.motion == Motion::Cut))
                .flat_map(|s| fluut_path::linearize(s, 1e-3))
                .map(|l| (l.start().unwrap().xyz, l.end().unwrap().xyz))
                .filter(|(a, b)| (a.z() - z).abs() < 1e-6 && (b.z() - z).abs() < 1e-6)
                .collect(),
        )
    }

    /// How far `p` is from them.
    pub fn distance(&self, p: [f64; 2]) -> f64 {
        (self.0.iter())
            .map(|(a, b)| {
                let (dx, dy) = (b.x() - a.x(), b.y() - a.y());
                let (px, py) = (p[0] - a.x(), p[1] - a.y());
                let l2 = dx * dx + dy * dy;
                let t = if l2 > 0.0 {
                    ((px * dx + py * dy) / l2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                libm::hypot(px - t * dx, py - t * dy)
            })
            .fold(f64::INFINITY, f64::min)
    }
}
