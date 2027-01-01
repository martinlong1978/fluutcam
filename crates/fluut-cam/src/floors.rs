// SPDX-License-Identifier: MIT OR Apache-2.0

//! The floors of a pocket, with the lower faces that are picked beside them
//! (#238).
//!
//! A floor is a picked face that is flat and level. Any other picked face
//! that lies at or below a floor and touches it, by itself or through other
//! such faces, is milled over at the depth of that floor: what it covers seen
//! from above is part of the area of the floor. Of several floors it goes
//! with the lowest one that is not below it.
//!
//! Whether faces touch is asked from above, and not from the edges that they
//! share: a channel whose wall stands upright under the edge of the floor is
//! beside it too. Nothing here says that the tool may go anywhere; that is for
//! [`crate::strategy`] to find out from the part itself.

use crate::drive::{Picked, flat_region, is_horizontal_plane};
use crate::geometry::{
    BodyGeom, EdgeRef, SetupGeometry, edge_points, face_id, face_z_range, flat_z,
};
use crate::overhang::seen_from_above;
use crate::region::{Region2, RegionFailure};
use crate::spike::pocket::swept_path;
use fluut_geom::{Interval, Point2};
use fluut_model::{Diagnostic, Sel};
use fluut_topo::BrepBody;
use fluut_topo::region::PickFace;

/// Faces this near to each other seen from above touch, mm: the edges of
/// real CAD files stand off their faces by some hundredths.
const TOUCH: f64 = 0.05;

/// The outline of a curved face seen from above is this part of the tolerance
/// exact.
const OUTLINE: f64 = 0.05;

const FIELD: &str = "geometry.drive_faces";

/// A floor and what is milled over with it.
#[derive(Clone, Debug)]
pub struct Floor {
    /// The flat face, and the lower ones that go with it.
    pub region: Region2,
    /// The height of the edges of the flat face.
    pub z: Interval,
    /// The highest place of the flat face: what stands on it is above that.
    pub top: f64,
}

impl Floor {
    /// A floor that is given as an area at the heights `z`.
    pub fn flat(region: Region2, z: Interval) -> Floor {
        Floor {
            region,
            z,
            top: z.hi,
        }
    }
}

/// A face that is no floor, as it is seen from above.
#[derive(Clone, Debug)]
pub struct Lower {
    pub id: String,
    /// What it covers; nothing for an upright face.
    pub area: Region2,
    /// The same, or for an upright face its edges, grown by [`TOUCH`].
    grown: Region2,
    /// Its highest place.
    pub top: f64,
}

impl Lower {
    /// The face `pick` of `body`.
    ///
    /// # Errors
    /// A message: the face cannot be looked at from above.
    pub fn of(body: &BrepBody, pick: &PickFace, id: &str, tol: f64) -> Result<Lower, String> {
        let faces: Vec<(&str, &BrepBody, u32)> =
            pick.faces.iter().map(|&f| (id, body, f)).collect();
        let area = seen_from_above(&faces, OUTLINE * tol)?.map_err(|e| e.to_string())?;
        let top = (pick.faces.iter())
            .map(|&f| face_z_range(body, f, tol).hi)
            .fold(f64::NEG_INFINITY, f64::max);
        let grown = if area.is_empty() {
            outline_grown(body, &pick.faces, tol)
        } else {
            area.try_offset(TOUCH)
        };
        Ok(Lower {
            id: id.to_owned(),
            grown: grown.map_err(|e| e.to_string())?,
            area,
            top,
        })
    }
}

/// The edges of `faces` seen from above, [`TOUCH`] wide on both sides.
fn outline_grown(body: &BrepBody, faces: &[u32], tol: f64) -> Result<Region2, RegionFailure> {
    let mut all = Region2::empty();
    let loops = faces.iter().flat_map(|&f| &body.faces[f as usize].loops);
    for &c in loops.flat_map(|&l| &body.loops[l as usize].coedges) {
        let e = body.coedges[c as usize].edge;
        let mut pts: Vec<Point2> = (edge_points(EdgeRef::Brep(body, e), tol).iter())
            .map(|p| Point2::new(p.x(), p.y()))
            .collect();
        pts.dedup_by(|a, b| a.distance(*b) < 1e-6);
        let one = swept_path(&pts, TOUCH);
        all = if all.is_empty() {
            one
        } else {
            all.try_union(&one)?
        };
    }
    Ok(all)
}

/// Whether two areas grown by [`TOUCH`] are side by side for some tenths of a
/// millimetre, and not at a corner only.
fn touch(a: &Region2, b: &Region2) -> Result<bool, RegionFailure> {
    if a.is_empty() || b.is_empty() {
        return Ok(false);
    }
    let ((al, ah), (bl, bh)) = (a.bbox(), b.bbox());
    if al.x() > bh.x() || bl.x() > ah.x() || al.y() > bh.y() || bl.y() > ah.y() {
        return Ok(false);
    }
    Ok(a.try_intersect(b)?.area() > 8.0 * TOUCH * TOUCH)
}

/// Which of `lower` can be reached from the area `from` through faces that
/// are no higher than `most`.
///
/// # Errors
/// The regions could not be calculated.
pub fn reached(from: &Region2, lower: &[Lower], most: f64) -> Result<Vec<bool>, RegionFailure> {
    let mut found = vec![false; lower.len()];
    let mut open = vec![from.try_offset(TOUCH)?];
    while let Some(a) = open.pop() {
        for (i, l) in lower.iter().enumerate() {
            if !found[i] && l.top <= most && touch(&a, &l.grown)? {
                found[i] = true;
                open.push(l.grown.clone());
            }
        }
    }
    Ok(found)
}

/// `a` and `b` as one area, without the slit that is left between two outlines
/// of the same edge.
fn joined(a: &Region2, b: &Region2, slit: f64) -> Result<Region2, RegionFailure> {
    a.try_offset(slit)?
        .try_union(&b.try_offset(slit)?)?
        .try_offset(-slit)
}

/// Gives each of `lower` to the lowest of `floors` that it touches and does
/// not stand over by more than `within`. Returns what is wrong with those that
/// go with none.
///
/// # Errors
/// The regions could not be calculated.
pub fn join_lower(
    floors: &mut [Floor],
    lower: &[Lower],
    within: f64,
    tol: f64,
) -> Result<Vec<Diagnostic>, RegionFailure> {
    let mut order: Vec<usize> = (0..floors.len()).collect();
    order.sort_by(|&a, &b| floors[a].top.total_cmp(&floors[b].top));
    let mut of: Vec<Option<usize>> = vec![None; lower.len()];
    for f in order {
        let found = reached(&floors[f].region, lower, floors[f].top + within)?;
        for (o, _) in of.iter_mut().zip(found).filter(|(o, r)| o.is_none() && *r) {
            *o = Some(f);
        }
    }
    let mut wrong = Vec::new();
    for (l, f) in lower.iter().zip(&of) {
        if f.is_some() {
            continue;
        }
        let mut beside: Option<f64> = None;
        for f in &*floors {
            if touch(&f.region.try_offset(TOUCH)?, &l.grown)? {
                beside = Some(beside.map_or(f.top, |z: f64| z.max(f.top)));
            }
        }
        wrong.push(match beside {
            Some(z) => Diagnostic::error(
                "param.geometry.drive_faces.above_floor",
                format!(
                    "face `{}` reaches up to Z {:.3}, above the picked floor beside it at Z \
                     {z:.3}, so the tool would cut into it there. Leave this face out",
                    l.id, l.top
                ),
            ),
            None => Diagnostic::error(
                "param.geometry.drive_faces.apart",
                format!(
                    "face `{}` is not flat and level, and it does not touch a picked floor that \
                     is at its height or above it, so there is no depth to cut it to. Pick the \
                     floor beside it too, or leave this face out",
                    l.id
                ),
            ),
        });
    }
    for (l, f) in lower.iter().zip(of) {
        if let Some(f) = f.filter(|_| !l.area.is_empty()) {
            floors[f].region = joined(&floors[f].region, &l.area, 0.5 * tol)?;
        }
    }
    Ok(wrong)
}

/// The kind of a picked face that is neither a floor nor beside one.
fn not_flat(id: &str) -> Diagnostic {
    Diagnostic::error(
        "param.geometry.drive_faces.kind",
        format!("face `{id}` is not planar and horizontal"),
    )
    .at(FIELD)
}

/// The floors among the picked faces. With `beside` other faces may be picked
/// next to them: it is how far such a face may stand above its floor and still
/// be at its height.
///
/// # Errors
/// A face that can be neither, and one whose edges do not close.
pub fn picked_floors(
    picks: &[Picked],
    sels: &[Sel],
    tol: f64,
    join: f64,
    beside: Option<f64>,
) -> Result<Vec<Floor>, Vec<Diagnostic>> {
    let mut floors = Vec::new();
    let mut lower = Vec::new();
    for p in picks {
        let flat = (p.body.pick_surface(&p.pick)).is_some_and(|s| is_horizontal_plane(&s.0));
        if flat {
            let (region, z) = flat_region(p.body, &p.pick.faces, tol, join)
                .map_err(|at| vec![crate::drive::face_open(&p.id, at).at(FIELD)])?;
            // A region of a mesh is as high as its points.
            let plane = match p.body.from_mesh {
                true => z.hi,
                false => flat_z(p.body, p.pick.faces[0], tol),
            };
            floors.push(Floor {
                region,
                z,
                top: z.hi.max(plane),
            });
            continue;
        }
        // The faces of a body that is picked whole are not picked one by one.
        if beside.is_none()
            || !sels
                .iter()
                .any(|s| matches!(s, Sel::Face(id) if *id == p.id))
        {
            return Err(vec![not_flat(&p.id)]);
        }
        lower.push(p);
    }
    let Some(first) = lower.first() else {
        return Ok(floors);
    };
    if floors.is_empty() {
        return Err(vec![not_flat(&first.id)]);
    }
    let seen: Vec<Lower> = (lower.iter())
        .map(|p| Lower::of(p.body, &p.pick, &p.id, tol))
        .collect::<Result<_, _>>()
        .map_err(|m| vec![Diagnostic::error("param.geometry.drive_faces.kind", m).at(FIELD)])?;
    let within = beside.unwrap_or(0.0);
    let wrong = join_lower(&mut floors, &seen, within, tol).unwrap_or_else(|e| e.raise());
    if !wrong.is_empty() {
        return Err(wrong.into_iter().map(|d| d.at(FIELD)).collect());
    }
    Ok(floors)
}

/// The faces of the model that can be picked beside the area `from` of a floor
/// whose top is at `most`: no floors themselves, not in `but`, and next to the
/// floor or to another of them. Only faces near the rectangle round `near` are
/// looked at. The second value of each says whether the face is flat and level.
///
/// # Errors
/// The regions could not be calculated.
pub fn lower_beside(
    g: &SetupGeometry,
    from: &Region2,
    near: &Region2,
    most: f64,
    but: impl Fn(&str) -> bool,
    tol: f64,
    monitor: Option<&dyn crate::Monitor>,
) -> Result<Vec<(Lower, bool)>, RegionFailure> {
    if near.is_empty() {
        return Ok(Vec::new());
    }
    let (lo, hi) = near.bbox();
    let mut all = Vec::new();
    let mut flat = Vec::new();
    for b in &g.bodies {
        let BodyGeom::Brep(body) = &b.geom else {
            continue;
        };
        for pick in body.pick_faces() {
            crate::monitor::check(monitor);
            let id = face_id(&b.id, pick.id);
            if but(&id) {
                continue;
            }
            let Some(at) = pick
                .faces
                .iter()
                .map(|&f| body.face_box(f, tol))
                .reduce(|a, b| a.union(&b))
            else {
                continue;
            };
            let beside = at.min.x() > hi.x()
                || at.max.x() < lo.x()
                || at.min.y() > hi.y()
                || at.max.y() < lo.y();
            if beside || at.min.z() > most {
                continue;
            }
            // A face that cannot be looked at is not offered.
            if let Ok(l) = Lower::of(body, &pick, &id, tol)
                && l.top <= most
            {
                flat.push(
                    body.pick_surface(&pick)
                        .is_some_and(|s| is_horizontal_plane(&s.0)),
                );
                all.push(l);
            }
        }
    }
    let found = reached(from, &all, most)?;
    Ok((all.into_iter().zip(flat).zip(found))
        .filter(|(_, f)| *f)
        .map(|(l, _)| l)
        .collect())
}
