// SPDX-License-Identifier: MIT OR Apache-2.0

//! Solids of revolution about a vertical axis, for parts with lips: exact
//! planes, cylinders, cones, spheres and tori from a profile.

#![allow(dead_code)]

use fluut_cam::cutter::synth::{Builder, line};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_geom::{Curve3, Frame, Interval, Point3, Surface, Vec3};
use std::f64::consts::{PI, TAU};

/// One step of a profile, from the last point to this one.
#[derive(Clone, Copy, Debug)]
pub enum To {
    /// A line to `(radius, z)`.
    Line(f64, f64),
    /// An arc about `(radius, z)` to a point, counter-clockwise with the
    /// radius to the right and Z up when `ccw` (a bulge), else a hollow.
    Arc {
        centre: [f64; 2],
        to: [f64; 2],
        ccw: bool,
    },
}

impl To {
    fn end(self) -> [f64; 2] {
        match self {
            To::Line(r, z) => [r, z],
            To::Arc { to, .. } => to,
        }
    }
}

/// A turned solid and its profile.
#[derive(Debug)]
pub struct Turned {
    pub geometry: SetupGeometry,
    /// `(z, radius)` of points along the profile, 1 µm or less apart, the
    /// lowest first; the radius is the largest of the point and all above.
    profile: Vec<[f64; 2]>,
}

impl Turned {
    /// The largest radius the part has anywhere above `z` (within 1 µm), 0
    /// above its top.
    pub fn reach_above(&self, z: f64) -> f64 {
        let i = self.profile.partition_point(|p| p[0] <= z);
        self.profile.get(i).map_or(0.0, |p| p[1])
    }
}

/// [`Turned::profile`] of points `(radius, z)`.
fn reach(points: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut p: Vec<[f64; 2]> = points.into_iter().map(|[r, z]| [z, r]).collect();
    p.sort_by(|a, b| a[0].total_cmp(&b[0]));
    for i in (0..p.len() - 1).rev() {
        p[i][1] = p[i][1].max(p[i + 1][1]);
    }
    p
}

/// Points along the profile that starts at `(0, z0)`.
fn points(z0: f64, steps: &[To]) -> Vec<[f64; 2]> {
    let mut out = vec![[0.0, z0]];
    let mut at = [0.0, z0];
    for s in steps {
        let to = s.end();
        const N: usize = 25_000;
        out.extend((1..=N).map(|k| {
            let t = k as f64 / N as f64;
            match *s {
                To::Line(..) => [0, 1].map(|i| at[i] + t * (to[i] - at[i])),
                To::Arc { centre, ccw, .. } => {
                    let [a, b] = [at, to].map(|p| libm::atan2(p[1] - centre[1], p[0] - centre[0]));
                    let turn = if ccw {
                        (b - a).rem_euclid(TAU)
                    } else {
                        -(a - b).rem_euclid(TAU)
                    };
                    let r = libm::hypot(at[0] - centre[0], at[1] - centre[1]);
                    let (s, c) = libm::sincos(a + t * turn);
                    [centre[0] + r * c, centre[1] + r * s]
                }
            }
        }));
        at = to;
    }
    out
}

/// The solid turned from a profile that starts on the axis at `(0, z0)` and
/// ends on the axis, with the material on the left, about the vertical axis
/// through `(cx, cy)`.
pub fn turned([cx, cy]: [f64; 2], z0: f64, steps: &[To]) -> Turned {
    let mut b = Builder::new("turned");
    let frame = |z: f64, up: bool| {
        let axis = Vec3::new(0.0, 0.0, if up { 1.0 } else { -1.0 });
        Frame::new(Point3::new(cx, cy, z), axis, Vec3::new(1.0, 0.0, 0.0)).unwrap()
    };
    // Circles as two halves that meet at Y = cy: a section of a face whose
    // only edges are whole circles without a seam does not close.
    let circle = |b: &mut Builder, [r, z]: [f64; 2]| -> Option<[u32; 2]> {
        let c = Curve3::circle(frame(z, true), r)?;
        Some([0.0, PI].map(|lo| {
            let p = c.eval(lo);
            b.edge(Some(c.clone()), Interval { lo, hi: lo + PI }, p)
        }))
    };
    let mut at = [0.0, z0];
    let mut from = None;
    for s in steps {
        let to = s.end();
        let end = circle(&mut b, to);
        let (dr, dz) = (to[0] - at[0], to[1] - at[1]);
        let (surface, same) = match *s {
            To::Line(..) if dz == 0.0 => (Surface::plane(frame(at[1], true)), dr < 0.0),
            To::Line(..) if dr == 0.0 => (
                Surface::cylinder(frame(at[1].min(to[1]), true), at[0]).unwrap(),
                dz > 0.0,
            ),
            To::Line(..) => {
                // From the narrow end, widening along the axis.
                let (n, w) = if dr > 0.0 { (at, to) } else { (to, at) };
                let half = libm::atan2(w[0] - n[0], (w[1] - n[1]).abs());
                (
                    Surface::cone(frame(n[1], w[1] > n[1]), n[0], half).unwrap(),
                    dz > 0.0,
                )
            }
            To::Arc { centre, ccw, .. } => {
                let r = libm::hypot(at[0] - centre[0], at[1] - centre[1]);
                let f = frame(centre[1], true);
                let s = if centre[0] == 0.0 {
                    Surface::sphere(f, r)
                } else {
                    Surface::torus(f, centre[0], r)
                };
                (s.unwrap(), ccw)
            }
        };
        // Seen from outside the solid, the face is on the left of the circle
        // it starts at and on the right of the one it ends at.
        if dz == 0.0 && matches!(s, To::Line(..)) {
            let loops: Vec<Vec<(u32, bool)>> = [
                from.map(|[a, b]: [u32; 2]| vec![(a, true), (b, true)]),
                end.map(|[a, b]| vec![(b, false), (a, false)]),
            ]
            .into_iter()
            .flatten()
            .collect();
            b.face(surface, same, &loops);
        } else {
            let sides = [1.0, -1.0].map(|x| {
                let p = |[r, z]: [f64; 2]| Point3::new(cx + x * r, cy, z);
                let (c, range) = match *s {
                    To::Line(..) => line(p(at), p(to)).unwrap(),
                    To::Arc { centre, ccw, .. } => {
                        let o = p(centre);
                        // The arc turns about -Y on the +X side when it is
                        // counter-clockwise in (radius, Z).
                        let y = if ccw { -x } else { x };
                        let f = Frame::new(o, Vec3::new(0.0, y, 0.0), p(at) - o).unwrap();
                        let d = p(to) - o;
                        let turn = libm::atan2(d.dot(f.y().get()), d.dot(f.x.get()));
                        let hi = turn.rem_euclid(TAU);
                        let r = p(at).distance(o);
                        (Curve3::circle(f, r).unwrap(), Interval { lo: 0.0, hi })
                    }
                };
                b.edge(Some(c), range, p(at))
            });
            for h in 0..2 {
                let mut l = Vec::new();
                l.extend(from.map(|e: [u32; 2]| (e[h], true)));
                l.push((sides[1 - h], true));
                l.extend(end.map(|e| (e[h], false)));
                l.push((sides[h], false));
                b.face(surface.clone(), same, &[l]);
            }
        }
        (at, from) = (to, end);
    }
    let mut body = b.build();
    body.shells[0].closed = true;
    Turned {
        geometry: SetupGeometry {
            bodies: vec![SetupBody {
                id: "b-t".into(),
                geom: BodyGeom::Brep(body),
            }],
        },
        profile: reach(points(z0, steps)),
    }
}

/// A Ø16 stem 20 mm high with a Ø28 disc round it from Z 11 to Z 14.
pub fn mushroom() -> Turned {
    turned(
        [0.0; 2],
        0.0,
        &[
            To::Line(8.0, 0.0),
            To::Line(8.0, 11.0),
            To::Line(14.0, 11.0),
            To::Line(14.0, 14.0),
            To::Line(8.0, 14.0),
            To::Line(8.0, 20.0),
            To::Line(0.0, 20.0),
        ],
    )
}

/// The same stem with a sharp sloped lip, widest (Ø28) at Z 12.5.
pub fn sloped_lip() -> Turned {
    turned(
        [0.0; 2],
        0.0,
        &[
            To::Line(8.0, 0.0),
            To::Line(8.0, 10.5),
            To::Line(14.0, 12.5),
            To::Line(8.0, 14.5),
            To::Line(8.0, 20.0),
            To::Line(0.0, 20.0),
        ],
    )
}

/// The same stem with a round bead, widest (Ø20.4) at Z 12.5.
pub fn round_lip() -> Turned {
    let arc = |to| To::Arc {
        centre: [8.0, 12.5],
        to,
        ccw: true,
    };
    turned(
        [0.0; 2],
        0.0,
        &[
            To::Line(8.0, 0.0),
            To::Line(8.0, 10.1),
            arc([10.4, 12.5]),
            arc([8.0, 14.9]),
            To::Line(8.0, 20.0),
            To::Line(0.0, 20.0),
        ],
    )
}

/// A Ø14 ball, its centre at Z 12.5, on a Ø10 stem.
pub fn ball_on_a_stem() -> Turned {
    turned(
        [0.0; 2],
        0.0,
        &[
            To::Line(5.0, 0.0),
            To::Line(5.0, 12.5 - 24f64.sqrt()),
            To::Arc {
                centre: [0.0, 12.5],
                to: [0.0, 19.5],
                ccw: true,
            },
        ],
    )
}
