// SPDX-License-Identifier: MIT OR Apache-2.0

//! The faces of a rotary Setup's bodies for the check face by face (D11 §5,
//! #128), and the message that names those it could not check.

use fluut_cam::cutter::geom::Prim;
use fluut_cam::cutter::solve::{ContactOn, SolveStats};
use fluut_cam::cutter::{BuildOptions, Cutter, DropOptions, QueryGeometry, drop};
use fluut_cam::geometry::{BodyGeom, SetupGeometry, face_id};
use fluut_geom::{Aabb3, Point3, Surface, Tol};
use fluut_model::Diagnostic;
use fluut_sim::faces::{FaceCheck, FacePoint, PartFaces, Unchecked};
use glam::DVec3;

/// Places a side of a body where its top is looked at for which way its
/// faces point.
const LOOKS: usize = 24;
/// Faces named in the message for each reason; the others are counted.
const NAMED: usize = 12;

/// A body with its faces' outsides.
#[derive(Debug)]
struct Body<'a> {
    q: QueryGeometry<'a>,
    /// `1` when a face's normal, turned by its sense, points out of the
    /// body, `-1` when all point in; `None` when they do not agree.
    out: Option<f64>,
}

/// The faces of a Setup's bodies. A face is what a user picks: for a mesh, a
/// group of triangles, each a piece.
#[derive(Debug)]
pub(super) struct ModelFaces<'a> {
    bodies: Vec<Body<'a>>,
    /// Body, face and picked face of each piece.
    pieces: Vec<(u32, u32, u32)>,
    /// The id of each picked face.
    names: Vec<String>,
    tol: Tol,
}

/// Which way the faces of `q` point: seen from above, the top of a body has
/// its outside up. One place in twenty may say otherwise.
fn outside(q: &QueryGeometry<'_>) -> Option<f64> {
    let b = (0..q.prims.len() as u32).fold(Aabb3::empty(), |b, i| b.union(q.prim_box(i)));
    // A ball: its contact with round faces has a closed form.
    let tip = Cutter::ball(1e-2)?;
    let mut st = SolveStats::default();
    let (mut up, mut down) = (0usize, 0usize);
    for i in 0..LOOKS * LOOKS {
        // Off the middle and other lines of symmetry.
        let at = |lo: f64, hi: f64, k: usize| lo + (hi - lo) * (k as f64 + 0.437) / LOOKS as f64;
        let x = at(b.min.x(), b.max.x(), i % LOOKS);
        let y = at(b.min.y(), b.max.y(), i / LOOKS);
        let Some(c) = drop(q, &tip, x, y, &DropOptions::default(), &mut st) else {
            continue;
        };
        let ContactOn::Face { face, u, v } = c.on else {
            continue;
        };
        let f = &q.body.faces[face as usize];
        let Some(n) = q.body.surfaces[f.surface as usize].normal(u, v) else {
            continue;
        };
        let z = if f.same_sense {
            n.get().z()
        } else {
            -n.get().z()
        };
        if z > 1e-3 {
            up += 1;
        } else if z < -1e-3 {
            down += 1;
        }
    }
    let few = (up + down) / 20;
    if down <= few {
        Some(1.0)
    } else if up <= few {
        Some(-1.0)
    } else {
        None
    }
}

impl<'a> ModelFaces<'a> {
    pub fn new(g: &'a SetupGeometry) -> ModelFaces<'a> {
        let opts = BuildOptions::default();
        let mut out = ModelFaces {
            bodies: Vec::new(),
            pieces: Vec::new(),
            names: Vec::new(),
            tol: Tol::for_machining(1e-3, 1e-3),
        };
        for b in &g.bodies {
            let BodyGeom::Brep(body) = &b.geom else {
                continue;
            };
            let at = out.bodies.len() as u32;
            let mut face = vec![u32::MAX; body.faces.len()];
            for pick in body.pick_faces() {
                for &f in pick.faces.iter() {
                    face[f as usize] = out.names.len() as u32;
                }
                out.names.push(face_id(&b.id, pick.id));
            }
            let pieces = face.iter().enumerate().filter(|(_, p)| **p != u32::MAX);
            out.pieces.extend(pieces.map(|(f, &p)| (at, f as u32, p)));
            // The faces it lacks count as not checked, and are an error of the
            // simulation (`super::blind`).
            let (q, _) = QueryGeometry::partial(body, &opts, |_| true);
            out.bodies.push(Body {
                out: outside(&q),
                q,
            });
        }
        out
    }

    fn surface(&self, f: usize) -> (&Body<'a>, u32, &Surface) {
        let (b, face, _) = self.pieces[f];
        let b = &self.bodies[b as usize];
        let s = b.q.body.faces[face as usize].surface;
        (b, face, &b.q.body.surfaces[s as usize])
    }

    /// The faces of `check` that were not checked, by reason, as a warning.
    pub fn unchecked(&self, check: &FaceCheck) -> Option<Diagnostic> {
        if check.unchecked.is_empty() {
            return None;
        }
        let reasons = [
            (
                Unchecked::Hidden,
                "no tool can reach them at any angle of A",
            ),
            (Unchecked::Outside, "they are outside the stock"),
            (
                Unchecked::Small,
                "they are too small, or the part behind them is too thin",
            ),
            (Unchecked::Shape, "their shape cannot be read"),
        ];
        let parts: Vec<String> = reasons
            .iter()
            .filter_map(|(why, text)| {
                let ids: Vec<&str> = check
                    .unchecked
                    .iter()
                    .filter(|x| x.1 == *why)
                    .map(|x| self.names.get(x.0).map_or("?", String::as_str))
                    .collect();
                if ids.is_empty() {
                    return None;
                }
                let more = match ids.len().saturating_sub(NAMED) {
                    0 => String::new(),
                    n => format!(" and {n} more"),
                };
                let named = ids[..ids.len().min(NAMED)].join(", ");
                Some(format!("{text}: {named}{more}"))
            })
            .collect();
        let n = check.unchecked.len();
        Some(Diagnostic::warning(
            "sim.face.unchecked",
            format!(
                "{n} of the part's {} faces {} not checked for gouges and rest; {}",
                n + check.checked,
                if n == 1 { "is" } else { "are" },
                parts.join("; ")
            ),
        ))
    }
}

impl PartFaces for ModelFaces<'_> {
    fn count(&self) -> usize {
        self.pieces.len()
    }

    fn face(&self, f: usize) -> usize {
        self.pieces[f].2 as usize
    }

    fn uv(&self, f: usize) -> Option<[f64; 4]> {
        let (b, face, _) = self.surface(f);
        b.out?;
        let uv = b.q.faces[face as usize].as_ref()?.trim.uv_box();
        Some([uv.u.lo, uv.u.hi, uv.v.lo, uv.v.hi])
    }

    fn flat(&self, f: usize) -> bool {
        matches!(self.surface(f).2, Surface::Plane { .. })
    }

    fn at(&self, f: usize, u: f64, v: f64) -> FacePoint {
        let (b, face, s) = self.surface(f);
        let (p, du, dv) = s.derivs1(u, v);
        let sense = if b.q.body.faces[face as usize].same_sense {
            1.0
        } else {
            -1.0
        };
        let out = sense * b.out.unwrap_or(1.0);
        FacePoint {
            p: p.0,
            du: du.0,
            dv: dv.0,
            normal: du.0.cross(dv.0).try_normalize().map(|n| n * out),
        }
    }

    fn holds(&self, f: usize, u: f64, v: f64) -> bool {
        let (b, face, _) = self.surface(f);
        b.q.faces[face as usize]
            .as_ref()
            .is_some_and(|q| q.trim.contains(u, v))
    }

    fn distance(&self, p: DVec3, within: f64) -> f64 {
        let p = Point3(p);
        self.bodies.iter().fold(within, |best, b| {
            let q = &b.q;
            // The nearest is the highest of the negative distances.
            -q.bvh.best_first(
                -best,
                |x| -x.distance(p),
                |i, _| match q.prims[i as usize] {
                    Prim::Face { face, uv } => {
                        let s = q.body.faces[face as usize].surface;
                        let c = q.body.surfaces[s as usize].closest(p, uv, &self.tol);
                        let f = q.faces[face as usize].as_ref()?;
                        f.trim.contains(c.u, c.v).then_some(-c.dist)
                    }
                    Prim::Edge(e) => {
                        let e = &q.body.edges[e as usize];
                        let c = &q.body.curves[e.curve? as usize];
                        Some(-c.closest(p, e.range, &self.tol).1)
                    }
                    Prim::Vertex(v) => Some(-q.body.vertices[v as usize].p.distance(p)),
                },
            )
        })
    }
}

#[cfg(test)]
mod tests;
