// SPDX-License-Identifier: MIT OR Apache-2.0

//! The height of a picked face, edge or corner in the work frame of a Setup
//! (design D20 §4.3). The bodies are those of the model; `to_work` puts
//! them in the frame.
//!
//! A pick is level when its points lie within [`WITHIN`] of each other in Z,
//! and its height is then the highest of them: the safe side for a bottom,
//! because the tool cuts less and never more. What cannot be measured has no
//! height: nothing here guesses.

use crate::cutter::trim::Trim;
use crate::geometry::{BodyGeom, EdgeRef, SetupBody, edge_points, split_id};
use fluut_geom::{Affine, Interval, Point3, Surface, Vec3};
use fluut_model::params::Sel;
use fluut_topo::BrepBody;
use fluut_topo::region::PickFace;

/// How far the points of a level face or edge may be apart in Z, mm. Edges
/// of real files stand some micrometres off.
pub const WITHIN: f64 = 0.01;

/// Chord of the samples of curved edges, mm.
const CHORD: f64 = 1e-3;

/// Samples of a curved face along each parameter.
const SAMPLES: usize = 33;

/// Why a pick has no height.
#[derive(Clone, PartialEq, Debug)]
pub enum NoHeight {
    /// It is in no body.
    Missing,
    /// It is not level: its lowest and its highest Z.
    Slopes(Interval),
    /// The inside of the face cannot be measured.
    Unreadable,
}

/// The body that pick `sel` is in, by its id.
pub fn body_id(sel: &Sel) -> Option<String> {
    let prefix = match sel {
        Sel::Face(_) => "f-",
        Sel::Edge(_) => "e-",
        Sel::Vertex(_) => "v-",
        Sel::Body(_) | Sel::Artwork(_) => return None,
    };
    split_id(sel.id(), prefix).map(|x| x.0)
}

/// The Z of `sel`, which is in one of `bodies`, after `to_work`.
pub fn height<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    sel: &Sel,
    to_work: &Affine,
) -> Result<f64, NoHeight> {
    let z = extent(bodies, sel, to_work)?;
    // The bound itself is level, whatever the last digit of the frame is.
    if z.hi - z.lo <= WITHIN + 1e-9 {
        Ok(z.hi)
    } else {
        Err(NoHeight::Slopes(z))
    }
}

/// The lowest and the highest Z of `sel` after `to_work`.
pub fn extent<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    sel: &Sel,
    to_work: &Affine,
) -> Result<Interval, NoHeight> {
    let id = body_id(sel).ok_or(NoHeight::Missing)?;
    let mut bodies = bodies.into_iter();
    let body = bodies.find(|b| b.id == id).ok_or(NoHeight::Missing)?;
    let number = |prefix| split_id(sel.id(), prefix).map(|x| x.1);
    let z = |p: Point3| to_work.apply_point(p).z();
    let b = match &body.geom {
        BodyGeom::Brep(b) => b,
        // A drawing has curves, and neither faces nor corners.
        BodyGeom::Wire(w) => {
            let c = number("e-").and_then(|i| w.curve(i));
            let c = c.ok_or(NoHeight::Missing)?;
            return span(edge_points(EdgeRef::Wire(c), CHORD).into_iter().map(z))
                .ok_or(NoHeight::Unreadable);
        }
    };
    let out = match sel {
        Sel::Face(_) => {
            let pick = number("f-").and_then(|i| b.pick_face(i));
            face(b, &pick.ok_or(NoHeight::Missing)?, to_work)?
        }
        Sel::Edge(_) => {
            let i = number("e-").filter(|i| (*i as usize) < b.edges.len());
            let i = i.ok_or(NoHeight::Missing)?;
            let e = &b.edges[i as usize];
            let ends = [e.v0, e.v1].map(|v| b.vertices[v as usize].p);
            span(b.edge_points(i, CHORD).into_iter().chain(ends).map(z))
        }
        Sel::Vertex(_) => {
            let v = number("v-").and_then(|i| b.pick_corner(i));
            let v = v.ok_or(NoHeight::Missing)?;
            span([z(b.vertices[v as usize].p)])
        }
        Sel::Body(_) | Sel::Artwork(_) => return Err(NoHeight::Missing),
    };
    out.filter(|z| z.lo.is_finite() && z.hi.is_finite())
        .ok_or(NoHeight::Unreadable)
}

fn span(z: impl IntoIterator<Item = f64>) -> Option<Interval> {
    z.into_iter().fold(None, |a: Option<Interval>, z| {
        let a = a.unwrap_or(Interval { lo: z, hi: z });
        Some(Interval {
            lo: a.lo.min(z),
            hi: a.hi.max(z),
        })
    })
}

/// The normal of a plane with normal `n` after `to`, which may scale the axes
/// apart: by the cofactors, exact for quarter turns.
fn normal(to: &Affine, n: Vec3) -> Option<Vec3> {
    let m = to.matrix();
    let (x, y, z) = (m.x_axis, m.y_axis, m.z_axis);
    let n = y.cross(z) * n.x() + z.cross(x) * n.y() + x.cross(y) * n.z();
    let n = n.try_normalize()?;
    Some(Vec3::new(n.x, n.y, n.z))
}

fn face(b: &BrepBody, f: &PickFace<'_>, to_work: &Affine) -> Result<Option<Interval>, NoHeight> {
    let border = || {
        let loops = f.faces.iter().flat_map(|&i| &b.faces[i as usize].loops);
        let coedges = loops.flat_map(|&l| &b.loops[l as usize].coedges);
        coedges.flat_map(|&c| {
            let i = b.coedges[c as usize].edge;
            let e = &b.edges[i as usize];
            let ends = [e.v0, e.v1].map(|v| b.vertices[v as usize].p);
            b.edge_points(i, CHORD).into_iter().chain(ends)
        })
    };
    let points = border().map(|p| to_work.apply_point(p));
    // The triangles of a mesh have nothing beyond their corners.
    if b.from_mesh {
        return Ok(span(points.map(|p| p.z())));
    }
    let [i] = f.faces[..] else {
        return Err(NoHeight::Unreadable);
    };
    let surface = &b.surfaces[b.faces[i as usize].surface as usize];
    if let Surface::Plane { frame } = surface {
        let o = to_work.apply_point(frame.origin);
        let Some(n) = normal(to_work, frame.z.get()) else {
            return Err(NoHeight::Unreadable);
        };
        if n.x() == 0.0 && n.y() == 0.0 {
            return Ok(span([o.z()]));
        }
        // Steep: the edges say it, and it is not level anyway.
        if n.z().abs() < 0.5 {
            return Ok(span(points.map(|p| p.z())));
        }
        // The plane and not its edges, which may stand off it by the
        // tolerance of the model (as `geometry::flat_z`).
        let z = |p: Point3| o.z() - (n.x() * (p.x() - o.x()) + n.y() * (p.y() - o.y())) / n.z();
        return Ok(span(points.map(z)));
    }
    // A curved face can bulge inside a level edge: a dome is not level.
    let trim = Trim::build(b, i, CHORD).map_err(|_| NoHeight::Unreadable)?;
    let uv = trim.uv_box();
    let at = |k: usize| k as f64 / (SAMPLES - 1) as f64;
    let mut inside = Vec::new();
    for (j, k) in (0..SAMPLES).flat_map(|j| (0..SAMPLES).map(move |k| (j, k))) {
        let (u, v) = (uv.u.at(at(j)), uv.v.at(at(k)));
        if trim.contains(u, v) {
            inside.push(to_work.apply_point(surface.eval(u, v)).z());
        }
    }
    if inside.is_empty() {
        return Err(NoHeight::Unreadable);
    }
    Ok(span(points.map(|p| p.z()).chain(inside)))
}
