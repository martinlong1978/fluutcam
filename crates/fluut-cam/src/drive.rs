// SPDX-License-Identifier: MIT OR Apache-2.0

//! Drive geometry of the 2-D types from the Geometry group (D15 §2.3, §3,
//! §4): curve selections, vertical wall faces and planar floor faces.

use crate::blind::BlindFaces;
use crate::chain::{Chain, Piece, chain_loops, project_curve};
use crate::geometry::{
    BodyGeom, EdgeRef, SetupBody, SetupGeometry, edge_points, face_id, face_z_range,
};
use crate::path2::seg_closest;
use crate::region::{Inside, Loop2, Region2, Seg2};
use fluut_geom::{Interval, Point2, Point3, Surface};
use fluut_model::{Diagnostic, Sel};
use fluut_topo::region::{PickFace, loose_ends, outline};
use fluut_topo::{BrepBody, WireBody, WireCurve};

/// Below this, a normal component counts as zero (vertical walls) or a unit
/// one as exactly ±1 (horizontal faces).
const ANGLE: f64 = 1e-9;

/// The field of the faces that the user left out.
pub const EXCLUDED: &str = "geometry.excluded_faces";

fn missing(id: &str, field: &str) -> Diagnostic {
    Diagnostic::error(
        "param.geometry.selection.missing",
        format!("`{id}` is not in the model"),
    )
    .at(field)
}

/// A face of a selection: one face of an exact body, or a region of a mesh.
#[derive(Debug)]
pub struct Picked<'a> {
    pub body: &'a BrepBody,
    pub pick: PickFace<'a>,
    pub id: String,
}

/// The faces named by a face selection (bodies expand to all their faces),
/// minus `excluded`.
pub fn picks<'a>(
    g: &'a SetupGeometry,
    sels: &[Sel],
    excluded: &[Sel],
    field: &str,
) -> Result<Vec<Picked<'a>>, Diagnostic> {
    let mut out = Vec::new();
    for s in sels {
        match s {
            // Not in the model, but the user may say so all the same: see
            // `calculate`.
            Sel::Face(id) if field == EXCLUDED && g.is_lost_face(id) => {}
            Sel::Face(id) => {
                let (body, pick) = g.face(id).ok_or_else(|| missing(id, field))?;
                out.push(Picked {
                    body,
                    pick,
                    id: id.clone(),
                });
            }
            Sel::Body(id) => match &g.body(id).ok_or_else(|| missing(id, field))?.geom {
                BodyGeom::Brep(body) => out.extend(body.pick_faces().map(|pick| Picked {
                    body,
                    id: face_id(id, pick.id),
                    pick,
                })),
                BodyGeom::Wire(_) => {
                    return Err(Diagnostic::error(
                        "param.geometry.drive_faces.kind",
                        format!("`{id}` is a wire body and has no faces"),
                    )
                    .at(field));
                }
            },
            Sel::Edge(id) => {
                return Err(Diagnostic::error(
                    "param.geometry.drive_faces.kind",
                    format!("`{id}` is an edge, not a face"),
                )
                .at(field));
            }
            Sel::Vertex(id) => return Err(corner(id, field)),
            Sel::Artwork(id) => {
                return Err(Diagnostic::error(
                    "param.geometry.drive_faces.kind",
                    format!("artwork `{id}` has curves and no faces"),
                )
                .at(field));
            }
        }
    }
    let skip: Vec<&str> = excluded.iter().map(Sel::id).collect();
    out.retain(|p| !skip.contains(&p.id.as_str()));
    Ok(out)
}

/// The faces of [`picks`] one by one, each with the id of its pick: the
/// triangles of a region of a mesh share one. `(body, face index, id)`.
pub fn faces<'a>(
    g: &'a SetupGeometry,
    sels: &[Sel],
    excluded: &[Sel],
    field: &str,
) -> Result<Vec<(&'a BrepBody, u32, String)>, Diagnostic> {
    let picks = picks(g, sels, excluded, field)?;
    Ok(picks
        .iter()
        .flat_map(|p| p.pick.faces.iter().map(|&f| (p.body, f, p.id.clone())))
        .collect())
}

fn edge_piece(e: EdgeRef<'_>, tol: f64) -> Option<Piece> {
    match e {
        EdgeRef::Brep(b, i) => {
            let ed = &b.edges[i as usize];
            let c = &b.curves[ed.curve? as usize];
            Some(project_curve(c, ed.range, tol))
        }
        EdgeRef::Wire(c) => Some(project_curve(&c.curve, c.range, tol)),
    }
}

fn reversed(p: Piece) -> Piece {
    Piece {
        segs: p
            .segs
            .iter()
            .rev()
            .map(crate::path2::seg_reversed)
            .collect(),
        z: p.z,
    }
}

/// The edges of one face loop as pieces in loop order.
fn loop_pieces(b: &BrepBody, l: u32, tol: f64) -> Vec<Piece> {
    b.loops[l as usize]
        .coedges
        .iter()
        .filter_map(|&c| {
            let ce = &b.coedges[c as usize];
            let p = edge_piece(EdgeRef::Brep(b, ce.edge), tol)?;
            Some(if ce.forward { p } else { reversed(p) })
        })
        .collect()
}

/// A closed ring of points as one piece.
fn ring_piece(ring: &[Point3]) -> Piece {
    let xy = |p: Point3| Point2::new(p.x(), p.y());
    let mut z = Interval {
        lo: f64::INFINITY,
        hi: f64::NEG_INFINITY,
    };
    let mut segs = Vec::with_capacity(ring.len());
    for (i, &p) in ring.iter().enumerate() {
        z.lo = z.lo.min(p.z());
        z.hi = z.hi.max(p.z());
        segs.push(Seg2 {
            a: xy(p),
            b: xy(ring[(i + 1) % ring.len()]),
            bulge: 0.0,
        });
    }
    segs.retain(|s| s.a.distance(s.b) > 1e-12);
    Piece { segs, z }
}

/// `cam.geometry.face_open` at the first of `places`: the edges of the face
/// `id` do not close there.
pub fn face_open(id: &str, at: Point3) -> Diagnostic {
    Diagnostic::error(
        "cam.geometry.face_open",
        format!(
            "the edges of face `{id}` do not close at ({:.3}, {:.3}, {:.3}), so where it ends, \
             and what stands on it, is not known",
            at.x(),
            at.y(),
            at.z()
        ),
    )
}

/// The border of the picked face `id`: its loops, edge by edge, or the
/// outline of a region of a mesh, a piece per ring. The pieces of an exact
/// body are not chained here: whether they close is for the caller to see.
fn border_pieces(
    b: &BrepBody,
    faces: &[u32],
    id: &str,
    tol: f64,
) -> Result<Vec<Piece>, Diagnostic> {
    if b.from_mesh {
        if let Some(&at) = loose_ends(b, faces).first() {
            return Err(face_open(id, at));
        }
        return Ok(outline(b, faces).iter().map(|r| ring_piece(r)).collect());
    }
    let loops = faces.iter().flat_map(|&f| &b.faces[f as usize].loops);
    Ok(loops.flat_map(|&l| loop_pieces(b, l, tol)).collect())
}

/// The horizontal planar faces of a body, as picks.
fn horizontal_picks(b: &BrepBody) -> impl Iterator<Item = PickFace<'_>> {
    b.pick_faces()
        .filter(|p| b.pick_surface(p).is_some_and(|s| is_horizontal_plane(&s.0)))
}

/// Pieces of a curve selection (`drive_curves`, `boundary.curves`): wire
/// curves, edges, and the loops of planar faces.
pub fn curve_pieces(
    g: &SetupGeometry,
    sels: &[Sel],
    tol: f64,
    field: &str,
) -> Result<Vec<Piece>, Diagnostic> {
    let mut out = Vec::new();
    for s in sels {
        match s {
            Sel::Edge(id) => {
                let e = g.edge(id).ok_or_else(|| missing(id, field))?;
                out.extend(edge_piece(e, tol));
            }
            Sel::Face(id) => {
                let (b, p) = g.face(id).ok_or_else(|| missing(id, field))?;
                out.extend(border_pieces(b, &p.faces, id, tol)?);
            }
            Sel::Body(id) => match &whole(g, id, field)?.geom {
                BodyGeom::Wire(w) => {
                    for c in body_curves(w, id, field)? {
                        out.push(project_curve(&c.curve, c.range, tol));
                    }
                }
                BodyGeom::Brep(b) => {
                    for p in horizontal_picks(b) {
                        out.extend(border_pieces(b, &p.faces, &face_id(id, p.id), tol)?);
                    }
                }
            },
            Sel::Vertex(id) => return Err(corner(id, field)),
            Sel::Artwork(id) => {
                for c in artwork_curves(g, id, field)? {
                    out.push(project_curve(&c.curve, c.range, tol));
                }
            }
        }
    }
    Ok(out)
}

/// Body `id`, picked with all its curves: an error if it is a drawing and the
/// importer could not read one of them (#192). That one may be the island
/// that the toolpath must keep out of.
fn whole<'a>(g: &'a SetupGeometry, id: &str, field: &str) -> Result<&'a SetupBody, Diagnostic> {
    let b = g.body(id).ok_or_else(|| missing(id, field))?;
    match BlindFaces::lost_curves(b) {
        None => Ok(b),
        Some(lost) => Err(Diagnostic::error(
            "cam.geometry.curves_incomplete",
            format!(
                "{lost}, so a pick of the whole drawing can miss an outline or an island: repair \
                 the drawing, or pick its curves one by one"
            ),
        )
        .at(field)),
    }
}

/// The curves of the drawing `id` that a pick of it means: those that the
/// drawing shows, never none.
fn body_curves<'a>(
    w: &'a WireBody,
    id: &str,
    field: &str,
) -> Result<Vec<&'a WireCurve>, Diagnostic> {
    let out: Vec<_> = w.shown().collect();
    if out.is_empty() {
        return Err(all_hidden(id, field));
    }
    Ok(out)
}

fn all_hidden(id: &str, field: &str) -> Diagnostic {
    Diagnostic::error(
        "art.empty",
        format!("`{id}` has no curve that its drawing shows"),
    )
    .at(field)
}

/// The curves that a pick of artwork means: those of `a1` that its drawing
/// shows, or the one curve `a1/e-g1.1.17`. Never none: a pick that finds
/// nothing is an error, or the toolpath would seem to have nothing to do
/// (D19 §3.7).
fn artwork_curves<'a>(
    g: &'a SetupGeometry,
    id: &str,
    field: &str,
) -> Result<Vec<&'a WireCurve>, Diagnostic> {
    let artwork = id.split_once('/').map_or(id, |x| x.0);
    let mut bodies = g.artwork(artwork).peekable();
    if bodies.peek().is_none() {
        return Err(Diagnostic::error(
            "art.unknown",
            format!("Artwork `{artwork}` is not in the project, or not on this Sheet"),
        )
        .at(field));
    }
    if artwork != id {
        return match g.edge(id) {
            Some(EdgeRef::Wire(c)) => Ok(vec![c]),
            _ => Err(missing(id, field)),
        };
    }
    let mut out = Vec::new();
    for b in bodies {
        if let BodyGeom::Wire(w) = &whole(g, &b.id, field)?.geom {
            out.extend(w.shown());
        }
    }
    if out.is_empty() {
        return Err(all_hidden(id, field));
    }
    Ok(out)
}

pub fn is_horizontal_plane(s: &Surface) -> bool {
    matches!(s, Surface::Plane { frame } if frame.z.get().z().abs() > 1.0 - ANGLE)
}

/// A face whose surface contains the tool axis direction: a plane with a
/// horizontal normal, a cylinder about Z, or an extrusion along Z.
pub fn is_vertical_wall(s: &Surface) -> bool {
    match s {
        Surface::Plane { frame } => frame.z.get().z().abs() < ANGLE,
        Surface::Cylinder { frame, .. } => frame.z.get().z().abs() > 1.0 - ANGLE,
        Surface::Extrusion { dir, .. } => dir.get().z().abs() > 1.0 - ANGLE,
        _ => false,
    }
}

/// The lean of a wall of a mesh that counts as none: the part of its area
/// seen from above. Coordinates rounded to 32 bits and thin triangles keep
/// it from being zero.
const MESH_LEAN: f64 = 1e-3;

/// Whether a region of a mesh stands upright: seen from above it has (next
/// to) no area.
fn is_mesh_wall(b: &BrepBody, faces: &[u32]) -> bool {
    let (mut above, mut total) = (0.0, 0.0);
    for &f in faces {
        let face = &b.faces[f as usize];
        let ring: Vec<Point3> = face
            .loops
            .iter()
            .flat_map(|&l| &b.loops[l as usize].coedges)
            .map(|&c| b.vertices[b.coedge_ends(c).0 as usize].p)
            .collect();
        if let [p, q, r] = ring[..] {
            let a = (q - p).cross(r - p);
            above += a.z().abs();
            total += a.length();
        }
    }
    above <= MESH_LEAN * total
}

/// How far the bottom of a wall of a mesh may stand off its lowest point and
/// still be its bottom, mm.
const MESH_LEVEL: f64 = 1e-3;

/// The bottom (or top) edges of the outline `rings` of a wall of a mesh.
fn mesh_wall_edges(rings: &[Vec<Point3>], top: bool, out: &mut Vec<Piece>) {
    let zs = rings.iter().flatten().map(|p| p.z());
    let end = if top {
        zs.fold(f64::NEG_INFINITY, f64::max)
    } else {
        zs.fold(f64::INFINITY, f64::min)
    };
    let at = |p: Point3| (p.z() - end).abs() <= MESH_LEVEL;
    for ring in rings {
        for (i, &a) in ring.iter().enumerate() {
            let b = ring[(i + 1) % ring.len()];
            if at(a) && at(b) && a.distance(b) > 1e-12 {
                out.push(Piece {
                    segs: vec![Seg2 {
                        a: Point2::new(a.x(), a.y()),
                        b: Point2::new(b.x(), b.y()),
                        bulge: 0.0,
                    }],
                    z: Interval {
                        lo: a.z().min(b.z()),
                        hi: a.z().max(b.z()),
                    },
                });
            }
        }
    }
}

/// Bottom edges of vertical wall faces (`contour_2d` drive faces).
pub fn wall_pieces(
    g: &SetupGeometry,
    sels: &[Sel],
    excluded: &[Sel],
    tol: f64,
) -> Result<Vec<Piece>, Diagnostic> {
    wall_edges(g, sels, excluded, tol, false)
}

/// Bottom (or, with `top`, top) edges of vertical wall faces.
pub fn wall_edges(
    g: &SetupGeometry,
    sels: &[Sel],
    excluded: &[Sel],
    tol: f64,
    top: bool,
) -> Result<Vec<Piece>, Diagnostic> {
    let mut out = Vec::new();
    let ztol = g.tol_model().max(1e-6) * 10.0;
    for Picked { body: b, pick, id } in picks(g, sels, excluded, "geometry.drive_faces")? {
        let face = &b.faces[pick.faces[0] as usize];
        let wall = if b.from_mesh {
            is_mesh_wall(b, &pick.faces)
        } else {
            is_vertical_wall(&b.surfaces[face.surface as usize])
        };
        if !wall {
            return Err(Diagnostic::error(
                "param.geometry.drive_faces.kind",
                format!("face `{id}` is not a vertical wall"),
            )
            .at("geometry.drive_faces"));
        }
        if b.from_mesh {
            mesh_wall_edges(&outline(b, &pick.faces), top, &mut out);
            continue;
        }
        let f = pick.faces[0];
        let zr = face_z_range(b, f, tol);
        let lo = if top { zr.hi } else { zr.lo };
        for &l in &face.loops {
            for &c in &b.loops[l as usize].coedges {
                let ce = &b.coedges[c as usize];
                let pts = edge_points(EdgeRef::Brep(b, ce.edge), tol);
                if pts.iter().all(|p| (p.z() - lo).abs() <= ztol)
                    && let Some(p) = edge_piece(EdgeRef::Brep(b, ce.edge), tol)
                {
                    out.push(if ce.forward { p } else { reversed(p) });
                }
            }
        }
    }
    Ok(out)
}

/// Regions and Z of planar horizontal floor faces (`pocket_2d`).
pub fn floor_regions(
    g: &SetupGeometry,
    sels: &[Sel],
    excluded: &[Sel],
    tol: f64,
) -> Result<Vec<(Region2, Interval)>, Diagnostic> {
    let join = g.tol_model().max(1e-5);
    let picks = picks(g, sels, excluded, "geometry.drive_faces")?;
    let floors = crate::floors::picked_floors(&picks, sels, tol, join, None);
    let floors = floors.map_err(|mut d| d.swap_remove(0))?;
    Ok(floors.into_iter().map(|f| (f.region, f.z)).collect())
}

/// The region and Z of a horizontal face of an exact body, or of any set of
/// horizontal triangles of a mesh. Edges that meet within `join` close, and
/// those of one loop within `tol` where they do not otherwise.
///
/// An edge loop that does not close is an error, the place where it stops: it
/// may be the foot of an island, and without it the island is part of the
/// region.
pub fn flat_region(
    b: &BrepBody,
    faces: &[u32],
    tol: f64,
    join: f64,
) -> Result<(Region2, Interval), Point3> {
    let mut chains: Vec<Chain> = Vec::new();
    if b.from_mesh {
        if let Some(&at) = loose_ends(b, faces).first() {
            return Err(at);
        }
        // A ring is closed as it is.
        for ring in outline(b, faces) {
            chains.extend(closed_chains(vec![ring_piece(&ring)], tol, join)?);
        }
    } else {
        for &l in faces.iter().flat_map(|&f| &b.faces[f as usize].loops) {
            chains.extend(closed_chains(loop_pieces(b, l, tol), tol, join)?);
        }
    }
    let z = chains.iter().fold(
        Interval {
            lo: f64::INFINITY,
            hi: f64::NEG_INFINITY,
        },
        |z, c| Interval {
            lo: z.lo.min(c.z.lo),
            hi: z.hi.max(c.z.hi),
        },
    );
    Ok((nest(chains.iter().map(Chain::ccw_loop).collect()), z))
}

/// The pieces of one loop joined where they meet within `join`, or else
/// within `tol`; the place where they do not close if neither does. An open
/// chain no longer than the distance joined across is left over from the
/// joints and is nothing.
fn closed_chains(pieces: Vec<Piece>, tol: f64, join: f64) -> Result<Vec<Chain>, Point3> {
    let mut stops = None;
    for d in [join, join.max(tol)] {
        let (closed, open): (Vec<Chain>, Vec<Chain>) = chain_loops(pieces.clone(), d)
            .into_iter()
            .partition(|c| c.path.closed);
        match open.iter().find(|c| c.path.length() > d) {
            None => return Ok(closed),
            Some(c) => {
                stops.get_or_insert(c.stop());
            }
        }
    }
    match stops {
        Some(at) => Err(at),
        None => Ok(Vec::new()),
    }
}

/// Whether loop `l` is inside loop `o`, of loops that do not cross. They can
/// touch, so the point of `l` that decides is one that is off `o` (#209);
/// `On` when all of `l` runs along `o`.
pub(crate) fn place(l: &Loop2, o: &Loop2) -> Inside {
    /// A point this far off the other loop decides at once.
    const CLEAR: f64 = 0.1;
    let o = Region2 {
        loops: vec![if o.is_ccw() { o.clone() } else { o.reversed() }],
    };
    let Some(first) = l.segs().next().map(|s| s.point_at(0.5)) else {
        return Inside::Out;
    };
    if o.boundary_distance(first) > CLEAR {
        return o.contains(first);
    }
    // Else the point that is the farthest off. A segment can run along `o`
    // and leave it at one of its corners, so it is looked at between them.
    let mut far = (0.0, first);
    for s in l.segs() {
        let mut at = vec![0.0, 1.0];
        at.extend(o.segs().map(|e| seg_closest(&s, e.a)));
        at.sort_by(f64::total_cmp);
        for w in at.windows(2).filter(|w| w[1] > w[0]) {
            for k in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let p = s.point_at(w[0] + (w[1] - w[0]) * k);
                let d = o.boundary_distance(p);
                if d > far.0 {
                    far = (d, p);
                }
            }
        }
    }
    o.contains(far.1)
}

/// A region from simple, non-crossing loops: a loop inside an odd number of
/// others is a hole.
pub fn nest(loops: Vec<Loop2>) -> Region2 {
    let depth: Vec<usize> = (loops.iter().enumerate())
        .map(|(i, l)| {
            (loops.iter().enumerate())
                .filter(|&(j, o)| j != i && place(l, o) == Inside::In)
                .count()
        })
        .collect();
    let loops = loops
        .into_iter()
        .zip(depth)
        .map(|(l, d)| {
            let ccw = l.is_ccw();
            if (d % 2 == 0) == ccw { l } else { l.reversed() }
        })
        .collect();
    Region2 { loops }
}

/// Groups a region into areas: each outer loop with the holes inside it. A
/// hole goes to the smallest outline round it, which it may run along: what
/// an offset leaves where there is nothing is an outline with a hole as large.
pub fn areas(r: &Region2) -> Vec<Region2> {
    let mut out: Vec<Region2> = r
        .loops
        .iter()
        .filter(|l| l.is_ccw())
        .map(|l| Region2 {
            loops: vec![l.clone()],
        })
        .collect();
    for h in r.loops.iter().filter(|l| !l.is_ccw()) {
        if let Some(a) = out
            .iter_mut()
            .filter(|a| place(h, &a.loops[0]) != Inside::Out)
            .min_by(|a, b| a.loops[0].area().total_cmp(&b.loops[0].area()))
        {
            a.loops.push(h.clone());
        }
    }
    out
}

/// The selected curves as 3-D polylines `chord` apart, for Z lookups along
/// 3-D drive curves (`trace` curve mode). Same selections as
/// [`curve_pieces`].
pub fn curve_points(
    g: &SetupGeometry,
    sels: &[Sel],
    chord: f64,
    field: &str,
) -> Result<Vec<Vec<fluut_geom::Point3>>, Diagnostic> {
    let mut out = Vec::new();
    let loops = |b: &BrepBody, faces: &[u32], out: &mut Vec<Vec<_>>| {
        if b.from_mesh {
            for mut ring in outline(b, faces) {
                ring.push(ring[0]);
                out.push(ring);
            }
            return;
        }
        for &l in faces.iter().flat_map(|&f| &b.faces[f as usize].loops) {
            for &c in &b.loops[l as usize].coedges {
                let e = b.coedges[c as usize].edge;
                out.push(edge_points(EdgeRef::Brep(b, e), chord));
            }
        }
    };
    for s in sels {
        match s {
            Sel::Edge(id) => {
                let e = g.edge(id).ok_or_else(|| missing(id, field))?;
                out.push(edge_points(e, chord));
            }
            Sel::Face(id) => {
                let (b, p) = g.face(id).ok_or_else(|| missing(id, field))?;
                loops(b, &p.faces, &mut out);
            }
            Sel::Body(id) => match &whole(g, id, field)?.geom {
                BodyGeom::Wire(w) => {
                    for c in body_curves(w, id, field)? {
                        out.push(edge_points(EdgeRef::Wire(c), chord));
                    }
                }
                BodyGeom::Brep(b) => {
                    for p in horizontal_picks(b) {
                        loops(b, &p.faces, &mut out);
                    }
                }
            },
            Sel::Vertex(id) => return Err(corner(id, field)),
            Sel::Artwork(id) => {
                for c in artwork_curves(g, id, field)? {
                    out.push(edge_points(EdgeRef::Wire(c), chord));
                }
            }
        }
    }
    Ok(out)
}

/// A selection holds no corners: only a height is tied to one.
fn corner(id: &str, field: &str) -> Diagnostic {
    Diagnostic::error(
        "param.geometry.drive_faces.kind",
        format!("`{id}` is a corner, and only a height can be tied to one"),
    )
    .at(field)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(at: f64, size: f64) -> Loop2 {
        Region2::rect(at, at, at + size, at + size).loops.remove(0)
    }

    /// The areas of `loops` by outline, smallest first: the size of the
    /// outline and the number of holes.
    fn found(loops: &[Loop2]) -> Vec<(f64, usize)> {
        let r = Region2 {
            loops: loops.to_vec(),
        };
        let mut v: Vec<(f64, usize)> = (areas(&r).iter())
            .map(|a| (a.loops[0].area().round(), a.loops.len() - 1))
            .collect();
        v.sort_by(|a, b| a.0.total_cmp(&b.0));
        v
    }

    #[test]
    fn a_hole_goes_to_the_smallest_outline_round_it() {
        // A strip beside a wall, thinner than what lies in it with a hole of
        // its own: what is left of the strip is the smaller of the two.
        let (strip, wall) = (square(0.0, 40.0), square(0.1, 39.8).reversed());
        let (inner, hole) = (square(10.0, 20.0), square(19.0, 2.0).reversed());
        let want = vec![(400.0, 1), (1600.0, 1)];
        assert_eq!(
            found(&[strip.clone(), wall.clone(), inner.clone(), hole.clone()]),
            want
        );
        assert_eq!(found(&[hole, inner, wall, strip]), want);
    }

    #[test]
    fn a_hole_along_its_whole_outline_is_not_lost() {
        // What an offset leaves where there is nothing: taken as an outline
        // without a hole it would be all of its inside.
        let (thin, edge) = (square(10.0, 20.0), square(10.0, 20.0).reversed());
        assert_eq!(found(&[thin.clone(), edge.clone()]), vec![(400.0, 1)]);
        let (strip, wall) = (square(0.0, 40.0), square(0.1, 39.8).reversed());
        assert_eq!(
            found(&[strip, wall, thin, edge]),
            vec![(400.0, 1), (1600.0, 1)]
        );
    }

    #[test]
    fn a_hole_that_touches_the_outline_stays_in_it() {
        // Along a side and in a corner, and an outline beside it that
        // touches the hole from outside.
        let (outer, beside) = (square(0.0, 10.0), square(10.0, 5.0));
        let hole = square(6.0, 4.0).reversed();
        assert_eq!(found(&[beside, outer, hole]), vec![(25.0, 0), (100.0, 1)]);
    }
}
