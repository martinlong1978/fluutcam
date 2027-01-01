// SPDX-License-Identifier: MIT OR Apache-2.0

//! A plate with many raised shapes and openings, made twice: with sharp
//! upper edges, and with each of them chamfered as a 90° V tool should leave
//! them. How each shape is made says on which side of its edge the part is,
//! without a question to the program.

#![allow(dead_code)]

use super::cam::load;
use super::parts::{Rng, decimals, placed};
use super::step::{Kind, Profile, Writer};
use fluut_cam::geometry::{SetupGeometry, face_id};

/// The side of a square cell with one shape in it, mm.
const CELL: f64 = 20.0;
/// The top of the plate.
pub const TOP: f64 = 10.0;

#[derive(Clone, Copy, Debug)]
pub enum Form {
    Round(f64),
    Rect(f64, f64),
}

/// A shape from the top of the plate to the height `to`: raised if that is
/// higher, else an opening.
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub at: [f64; 2],
    pub form: Form,
    pub deg: f64,
    pub to: f64,
}

impl Shape {
    pub fn raised(&self) -> bool {
        self.to > TOP
    }

    /// The height of its upper edge.
    pub fn edge(&self) -> f64 {
        self.to.max(TOP)
    }

    /// Its outline, wider by `by` on every side.
    pub fn outline(&self, by: f64) -> Profile {
        let [x, y] = self.at;
        match self.form {
            Form::Round(r) => Profile::circle(x, y, r + by),
            Form::Rect(w, d) => {
                let (w, d) = (0.5 * w + by, 0.5 * d + by);
                placed(&Profile::rect(-w, -d, w, d), self.deg, self.at)
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct Plate {
    pub size: [f64; 2],
    pub shapes: Vec<Shape>,
}

impl Plate {
    /// One shape in each of `nx` × `ny` cells, every second one raised.
    pub fn random(rng: &mut Rng, nx: usize, ny: usize) -> Plate {
        let mut shapes = Vec::new();
        for i in 0..nx {
            for j in 0..ny {
                let at = [i, j].map(|k| (k as f64 + 0.5) * CELL + rng.at(-0.5, 0.5));
                let (a, b) = (rng.size(3.0, 9.0), rng.size(3.0, 9.0));
                shapes.push(Shape {
                    at,
                    form: if rng.chance(0.5) {
                        Form::Round(0.5 * a)
                    } else {
                        Form::Rect(a, b)
                    },
                    deg: if rng.chance(0.3) {
                        0.0
                    } else {
                        rng.at(0.0, 180.0)
                    },
                    to: if (i + j) % 2 == 0 {
                        // Low enough for the cone over the edges beside it.
                        rng.size(TOP + 2.0, TOP + 3.0)
                    } else if rng.chance(0.4) {
                        0.0
                    } else {
                        rng.size(1.0, TOP - 2.0)
                    },
                });
            }
        }
        // The picks in no order.
        for i in (1..shapes.len()).rev() {
            shapes.swap(i, rng.pick(i + 1));
        }
        Plate {
            size: [nx as f64 * CELL, ny as f64 * CELL],
            shapes,
        }
    }

    /// The part with sharp edges. Faces: 0 to 3 the sides, 4 the top, then
    /// for each shape its walls and its floor or top, if it has one; last the
    /// underside.
    pub fn sharp(&self) -> SetupGeometry {
        self.made(0.0)
    }

    /// The part with a chamfer of `c` at 45° on every upper edge.
    pub fn chamfered(&self, c: f64) -> SetupGeometry {
        self.made(c)
    }

    /// The ids of the walls of shape `i` of [`Plate::sharp`], and with `None`
    /// those of the plate itself.
    pub fn walls(&self, i: Option<usize>) -> Vec<String> {
        let count = |s: &Shape| s.outline(0.0).pts.len() as u32;
        let (from, n) = match i {
            None => (0, 4),
            Some(i) => {
                let before = |s: &Shape| count(s) + u32::from(s.to > 0.0);
                let from = 5 + self.shapes[..i].iter().map(before).sum::<u32>();
                (from, count(&self.shapes[i]))
            }
        };
        (from..from + n).map(|k| face_id("b-1", k)).collect()
    }

    fn made(&self, c: f64) -> SetupGeometry {
        let mut w = Writer::new([0.0; 3]);
        let [x, y] = self.size;
        let sides = Profile::rect(0.0, 0.0, x, y);
        let top = Profile::rect(c, c, x - c, y - c);
        w.walls(&sides, 0.0, TOP - c, true);
        if c > 0.0 {
            bevel(&mut w, None, &sides, &top, TOP, c);
        }
        let holes: Vec<Profile> = (self.shapes.iter())
            .map(|s| s.outline(if s.raised() { 0.0 } else { c }))
            .collect();
        w.cap(&top, &holes, TOP, true);
        for s in &self.shapes {
            let foot = s.outline(0.0);
            let round = match s.form {
                Form::Round(r) => Some((s.at, r)),
                Form::Rect(..) => None,
            };
            if s.raised() {
                let cap = s.outline(-c);
                w.walls(&foot, TOP, s.to - c, true);
                if c > 0.0 {
                    bevel(
                        &mut w,
                        round.map(|(p, r)| (p, r, r - c)),
                        &foot,
                        &cap,
                        s.to,
                        c,
                    );
                }
                w.cap(&cap, &[], s.to, true);
            } else {
                w.walls(&foot, s.to, TOP - c, false);
                if c > 0.0 {
                    let rim = s.outline(c);
                    bevel(
                        &mut w,
                        round.map(|(p, r)| (p, r, r + c)),
                        &foot,
                        &rim,
                        TOP,
                        c,
                    );
                }
                if s.to > 0.0 {
                    w.cap(&foot, &[], s.to, true);
                }
            }
        }
        let through: Vec<Profile> = (self.shapes.iter())
            .filter(|s| s.to == 0.0)
            .map(|s| s.outline(0.0))
            .collect();
        w.cap(&sides, &through, 0.0, false);
        let mut g = load(&decimals(&w.finish("plate")));
        g.bodies[0].id = "b-1".into();
        g
    }
}

/// The chamfer from the outline `low`, `c` below `z`, to `high` at `z`. A
/// round one is about a centre, with the lower and the upper radius.
fn bevel(
    w: &mut Writer,
    round: Option<([f64; 2], f64, f64)>,
    low: &Profile,
    high: &Profile,
    z: f64,
    c: f64,
) {
    if let Some((at, r0, r1)) = round {
        if r1 < r0 {
            w.frustum(at, r0, z - c, r1, z);
        } else {
            w.cone_end(at, r0, z - c, r1, z);
        }
        return;
    }
    let n = low.pts.len();
    for i in 0..n {
        let j = (i + 1) % n;
        let [p, q] = [low.pts[i], low.pts[j]].map(|p| [p[0], p[1], z - c]);
        let [u, v] = [high.pts[i], high.pts[j]].map(|p| [p[0], p[1], z]);
        let d = [q[0] - p[0], q[1] - p[1]];
        let l = libm::hypot(d[0], d[1]);
        let d = d.map(|x| x / l);
        // Out of the part: to the right of the edge, or into an opening.
        let out = if (u[0] - p[0]) * d[1] - (u[1] - p[1]) * d[0] < 0.0 {
            1.0
        } else {
            -1.0
        };
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let normal = [out * d[1] * k, -out * d[0] * k, k];
        let line = |a, b| (a, b, Kind::Line);
        let mut edges = vec![line(p, q), line(q, v), line(v, u), line(u, p)];
        if out < 0.0 {
            edges = vec![line(q, p), line(p, u), line(u, v), line(v, q)];
        }
        w.plane_face(&edges, normal, [d[0], d[1], 0.0]);
    }
}
