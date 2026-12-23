// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts of known faces for the rotary checks: outlines of lines and arcs
//! about the X axis, drawn out along X.

use crate::verify::Part;
use crate::verify::around::TurnedPart;
use crate::verify::around::faces::{FacePoint, PartFaces};
use glam::{DVec2, DVec3};

/// A piece of an outline in `(y, z)`, drawn out over `x`. Angles are from
/// +Z towards +Y.
#[derive(Clone, Debug)]
pub enum Piece {
    /// From `a` to `b` with the outside on the right hand.
    Wall { a: DVec2, b: DVec2, x: (f64, f64) },
    /// Of the cylinder of radius `r` about the axis, from outside.
    Arc {
        r: f64,
        t: (f64, f64),
        x: (f64, f64),
    },
    /// The end at `x` within the outline `of` (other pieces) and outside
    /// radius `r`, facing along `out`·X.
    End {
        x: f64,
        out: f64,
        of: Vec<Piece>,
        r: f64,
    },
}

/// A part by its pieces, each a face, seen turned by `theta`.
#[derive(Clone, Debug)]
pub struct Solid {
    pub pieces: Vec<Piece>,
    theta: f64,
}

fn dir(t: f64) -> DVec2 {
    let (s, c) = libm::sincos(t);
    DVec2::new(s, c)
}

/// Where the line `o + t·u` meets `p`, in `(y, z)`.
fn meets(p: &Piece, o: DVec2, u: DVec2, out: &mut Vec<f64>) {
    match *p {
        Piece::Wall { a, b, .. } => {
            let e = b - a;
            let det = u.perp_dot(e);
            if det.abs() > 1e-12 {
                let s = (a - o).perp_dot(u) / det;
                if (0.0..1.0).contains(&s) {
                    out.push((a - o).perp_dot(e) / det);
                }
            }
        }
        Piece::Arc { r, t, .. } => {
            let m = -o.dot(u);
            let h = r * r - (o + u * m).length_squared();
            if h > 0.0 {
                for t0 in [m - h.sqrt(), m + h.sqrt()] {
                    let q = o + u * t0;
                    if on_arc(libm::atan2(q.x, q.y), t) {
                        out.push(t0);
                    }
                }
            }
        }
        Piece::End { .. } => {}
    }
}

fn on_arc(a: f64, t: (f64, f64)) -> bool {
    (a - t.0).rem_euclid(std::f64::consts::TAU) <= t.1 - t.0
}

/// Whether `q` is within the outline `of`.
fn within(of: &[Piece], q: DVec2) -> bool {
    let mut n = Vec::new();
    // Not along any of the walls.
    let u = dir(0.123_456);
    of.iter().for_each(|p| meets(p, q, u, &mut n));
    n.iter().filter(|t| **t > 0.0).count() % 2 == 1
}

impl Solid {
    pub fn new(pieces: Vec<Piece>) -> Solid {
        Solid { pieces, theta: 0.0 }
    }

    /// The outline `of` drawn out over `x`, with its ends.
    pub fn prism(of: impl Fn((f64, f64)) -> Vec<Piece>, x: (f64, f64)) -> Solid {
        let mut p = of(x);
        for (x, out) in [(x.0, -1.0), (x.1, 1.0)] {
            let of = p.iter().take_while(|p| !matches!(p, Piece::End { .. }));
            let of = of.cloned().collect();
            p.push(Piece::End { x, out, of, r: 0.0 });
        }
        Solid::new(p)
    }

    /// A bar of radius `r` with a slot centred on the direction `alpha`,
    /// `2·w` wide, its floor `floor` from the axis; with `under`, the slot
    /// is `2·under.0` wide below `under.1` from the axis. In order: the
    /// outside, a wall, (the ceiling, the wall under it,) the floor, and the
    /// same back out; the ends.
    pub fn slotted(r: f64, alpha: f64, (w, floor): (f64, f64), under: Option<(f64, f64)>) -> Solid {
        let (e, f) = (DVec2::new(libm::cos(alpha), -libm::sin(alpha)), dir(alpha));
        let at = |across: f64, along: f64| e * across + f * along;
        let top = (r * r - w * w).sqrt();
        let half = libm::asin(w / r);
        // Clockwise round the material: down the wall on the −across side,
        // along the floor, up the other.
        let mut pts = vec![at(-w, top)];
        if let Some((u, below)) = under {
            pts.extend([at(-w, below), at(-u, below), at(-u, floor)]);
            pts.extend([at(u, floor), at(u, below), at(w, below)]);
        } else {
            pts.extend([at(-w, floor), at(w, floor)]);
        }
        pts.push(at(w, top));
        Solid::prism(
            |x| {
                let t = (alpha + half, alpha - half + std::f64::consts::TAU);
                let mut p = vec![Piece::Arc { r, t, x }];
                p.extend(pts.windows(2).map(|q| Piece::Wall {
                    a: q[1],
                    b: q[0],
                    x,
                }));
                p
            },
            (1.2, 38.8),
        )
    }
}

impl Part for Solid {
    fn top(&self, x: f64, y: f64) -> Option<f64> {
        // The line up in the turned part's frame, in the part's own.
        let (u, v) = (dir(self.theta), {
            let d = dir(self.theta);
            DVec2::new(d.y, -d.x)
        });
        let mut t = Vec::new();
        for p in &self.pieces {
            if let Piece::Wall { x: r, .. } | Piece::Arc { x: r, .. } = p
                && (r.0..=r.1).contains(&x)
            {
                meets(p, v * y, u, &mut t);
            }
        }
        t.into_iter().reduce(f64::max)
    }
}

impl TurnedPart for Solid {
    fn turned(&self, theta: f64) -> Box<dyn Part + '_> {
        Box::new(Solid {
            pieces: self.pieces.clone(),
            theta: self.theta + theta,
        })
    }

    fn faces(&self) -> &dyn PartFaces {
        self
    }
}

impl PartFaces for Solid {
    fn count(&self) -> usize {
        self.pieces.len()
    }

    fn face(&self, f: usize) -> usize {
        f
    }

    fn uv(&self, f: usize) -> Option<[f64; 4]> {
        Some(match &self.pieces[f] {
            Piece::Wall { x, .. } => [x.0, x.1, 0.0, 1.0],
            Piece::Arc { x, t, .. } => [x.0, x.1, t.0, t.1],
            Piece::End { of, .. } => {
                let r = of.iter().fold(0.0, |m: f64, p| match p {
                    Piece::Wall { a, b, .. } => m.max(a.length()).max(b.length()),
                    Piece::Arc { r, .. } => m.max(*r),
                    Piece::End { .. } => m,
                });
                [-r, r, -r, r]
            }
        })
    }

    fn flat(&self, f: usize) -> bool {
        !matches!(self.pieces[f], Piece::Arc { .. })
    }

    fn at(&self, f: usize, u: f64, v: f64) -> FacePoint {
        let yz = |x: f64, p: DVec2| DVec3::new(x, p.x, p.y);
        let (p, du, dv, n) = match &self.pieces[f] {
            Piece::Wall { a, b, .. } => {
                let e = *b - *a;
                let n = DVec2::new(e.y, -e.x).normalize();
                (yz(u, *a + e * v), DVec3::X, yz(0.0, e), yz(0.0, n))
            }
            Piece::Arc { r, .. } => {
                let d = dir(v);
                let e = DVec2::new(d.y, -d.x);
                (yz(u, d * *r), DVec3::X, yz(0.0, e * *r), yz(0.0, d))
            }
            Piece::End { x, out, .. } => {
                (DVec3::new(*x, u, v), DVec3::Y, DVec3::Z, DVec3::X * *out)
            }
        };
        FacePoint {
            p,
            du,
            dv,
            normal: Some(n),
        }
    }

    fn holds(&self, f: usize, u: f64, v: f64) -> bool {
        match &self.pieces[f] {
            Piece::Wall { x, .. } => x.0 <= u && u <= x.1 && (0.0..=1.0).contains(&v),
            Piece::Arc { x, t, .. } => x.0 <= u && u <= x.1 && t.0 <= v && v <= t.1,
            Piece::End { of, r, .. } => {
                let q = DVec2::new(u, v);
                q.length() >= *r && within(of, q)
            }
        }
    }

    fn distance(&self, p: DVec3, most: f64) -> f64 {
        let q = DVec2::new(p.y, p.z);
        let d = |x: (f64, f64), flat: f64| {
            let dx = (x.0 - p.x).max(p.x - x.1).max(0.0);
            (dx * dx + flat * flat).sqrt()
        };
        self.pieces.iter().fold(most, |m, f| {
            m.min(match f {
                Piece::Wall { a, b, x } => {
                    let e = *b - *a;
                    let t = ((q - *a).dot(e) / e.length_squared()).clamp(0.0, 1.0);
                    d(*x, (*a + e * t - q).length())
                }
                Piece::Arc { r, t, x } => {
                    let flat = if on_arc(libm::atan2(q.x, q.y), *t) {
                        (q.length() - r).abs()
                    } else {
                        (dir(t.0) * *r - q)
                            .length()
                            .min((dir(t.1) * *r - q).length())
                    };
                    d(*x, flat)
                }
                // Outside its outline the pieces round it are nearer.
                Piece::End { x, of, r, .. } if q.length() >= *r && within(of, q) => (p.x - x).abs(),
                Piece::End { .. } => f64::INFINITY,
            })
        })
    }
}
