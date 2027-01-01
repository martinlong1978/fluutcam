// SPDX-License-Identifier: MIT OR Apache-2.0

//! Re-import and entity identity (spec 03 §3.5).
//!
//! When a geometry file changes, its bodies, faces and edges are matched to
//! the ones loaded before:
//!
//! 0. by name, where both files name the entity (a linked `.craftx`
//!    model, or STEP face names; D06 §5.1);
//! 1. by persistent id: the same id (D06 §1.1) with an equal signature;
//! 2. by signature: surface kind, parameters and bounds within the
//!    modelling tolerance;
//! 3. by surface alone, when exactly one candidate is left (a face whose
//!    neighbours moved keeps its surface but not its bounds).
//!
//! A face of a mesh is a region of its triangles (D03 §1.2) with a number
//! that is a hash of them, so an equal id is the same region, wherever its
//! triangles are in the file. A flat that changed is matched as a plane; a
//! curved region that changed is not matched.
//!
//! The STEP reader gives no AP242 persistent ids, so the D06 id serves as
//! the persistent id. Selections of matched entities are rewritten;
//! selections of unmatched ones are kept and reported, never dropped.
//! Toolpath picks that store a name are re-found by that name with RFC
//! 0001's outcomes ([`PickReport`], [`crate::names`]).

use crate::names::{self, Part};
use fluut_cam::geometry::{BodyGeom, SetupBody, edge_id, face_id, vertex_id};
use fluut_geom::{Aabb3, Curve3, Interval, Point3, Surface};
use fluut_topo::BrepBody;
use fluut_topo::region::{PickFace, border_edges};
use std::collections::BTreeMap;

/// Chord for face bounds from edge samples, mm.
const CHORD: f64 = 1e-3;

/// Tolerance for the faces and edges of a mesh, whose file rounds its
/// coordinates to 32 bits, mm.
const MESH_TOL: f64 = 1e-3;

/// How an old entity found its new one.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum MatchedBy {
    Id,
    Name,
    Signature,
    Surface,
    /// By the fingerprint of a pick ([`crate::prints`]).
    Print,
}

/// Old id → new id and how, for every matched body, face and edge.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Matching {
    pub ids: BTreeMap<String, (String, MatchedBy)>,
}

impl Matching {
    pub fn new_id(&self, old: &str) -> Option<&str> {
        self.ids.get(old).map(|(n, _)| n.as_str())
    }

    /// The ids that change, for the remap edit.
    pub fn renames(&self) -> Vec<(String, String)> {
        self.ids
            .iter()
            .filter(|(o, (n, _))| o != &n)
            .map(|(o, (n, _))| (o.clone(), n.clone()))
            .collect()
    }
}

/// A geometric fingerprint: kind, parameters, and bounds.
#[derive(Clone, PartialEq, Debug)]
struct Sig {
    kind: u8,
    params: Vec<f64>,
    bounds: [f64; 6],
}

fn close(a: &[f64], b: &[f64], tol: f64) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(x, y)| (x - y).abs() <= tol)
}

impl Sig {
    fn same(&self, o: &Sig, tol: f64) -> bool {
        self.same_shape(o, tol) && close(&self.bounds, &o.bounds, tol)
    }

    fn same_shape(&self, o: &Sig, tol: f64) -> bool {
        self.kind == o.kind && !self.params.is_empty() && close(&self.params, &o.params, tol)
    }
}

fn v3(p: Point3) -> [f64; 3] {
    [p.x(), p.y(), p.z()]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A direction with its sign fixed, so a flipped axis compares equal.
fn line_dir(d: [f64; 3]) -> [f64; 3] {
    let flip = d.iter().find(|x| x.abs() > 1e-12).is_some_and(|x| *x < 0.0);
    if flip { d.map(|x| -x) } else { d }
}

/// The point of the line through `o` along unit `d` closest to the origin.
fn foot(o: [f64; 3], d: [f64; 3]) -> [f64; 3] {
    let t = dot(o, d);
    [o[0] - t * d[0], o[1] - t * d[1], o[2] - t * d[2]]
}

fn bounds_of(points: impl Iterator<Item = Point3>) -> [f64; 6] {
    let mut b = [
        f64::INFINITY,
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    for p in points {
        let q = v3(p);
        for i in 0..3 {
            b[i] = b[i].min(q[i]);
            b[i + 3] = b[i + 3].max(q[i]);
        }
    }
    b
}

pub(crate) fn curve_points(c: &Curve3, r: Interval) -> Vec<Point3> {
    match c {
        Curve3::Line { .. } => vec![c.eval(r.lo), c.eval(r.hi)],
        _ => c.tessellate(r, CHORD).into_iter().map(|(_, p)| p).collect(),
    }
}

fn face_sig(b: &BrepBody, f: &PickFace) -> Sig {
    let bounds = f
        .faces
        .iter()
        .map(|&i| face_bounds(b, i as usize))
        .reduce(|a, b| {
            std::array::from_fn(|i| {
                if i < 3 {
                    a[i].min(b[i])
                } else {
                    a[i].max(b[i])
                }
            })
        })
        .unwrap_or([0.0; 6]);
    let Some((surface, same_sense)) = b.pick_surface(f) else {
        // A curved region of a mesh: no surface to know it by.
        return Sig {
            kind: 6,
            params: Vec::new(),
            bounds,
        };
    };
    let sense = if same_sense { 1.0 } else { -1.0 };
    let (kind, params) = match &*surface {
        Surface::Plane { frame } => {
            let n = v3_vec(frame.z.get()).map(|x| x * sense);
            (0, vec![n[0], n[1], n[2], dot(n, v3(frame.origin))])
        }
        Surface::Cylinder { frame, r } => {
            let d = line_dir(v3_vec(frame.z.get()));
            let p = foot(v3(frame.origin), d);
            (1, vec![d[0], d[1], d[2], p[0], p[1], p[2], *r, sense])
        }
        Surface::Cone {
            frame,
            r,
            semi_angle,
        } => {
            let d = v3_vec(frame.z.get());
            let o = v3(frame.origin);
            (
                2,
                vec![d[0], d[1], d[2], o[0], o[1], o[2], *r, *semi_angle, sense],
            )
        }
        Surface::Sphere { frame, r } => {
            let o = v3(frame.origin);
            (3, vec![o[0], o[1], o[2], *r, sense])
        }
        Surface::Torus {
            frame,
            major,
            minor,
        } => {
            let d = line_dir(v3_vec(frame.z.get()));
            let o = v3(frame.origin);
            (
                4,
                vec![d[0], d[1], d[2], o[0], o[1], o[2], *major, *minor, sense],
            )
        }
        // Free-form surfaces match by bounds only.
        _ => (5, Vec::new()),
    };
    Sig {
        kind,
        params,
        bounds,
    }
}

/// Bounds of face `f` from its edges.
pub(crate) fn face_bounds(b: &BrepBody, f: usize) -> [f64; 6] {
    let mut pts = Vec::new();
    for &l in &b.faces[f].loops {
        for &c in &b.loops[l as usize].coedges {
            let e = &b.edges[b.coedges[c as usize].edge as usize];
            match e.curve {
                Some(ci) => pts.extend(curve_points(&b.curves[ci as usize], e.range)),
                None => pts.push(b.vertices[e.v0 as usize].p),
            }
        }
    }
    bounds_of(pts.into_iter())
}

/// Bounds of a wire body's curves.
pub(crate) fn wire_bounds(w: &fluut_topo::WireBody) -> [f64; 6] {
    bounds_of(
        w.curves
            .iter()
            .flat_map(|c| curve_points(&c.curve, c.range)),
    )
}

fn v3_vec(v: fluut_geom::Vec3) -> [f64; 3] {
    [v.x(), v.y(), v.z()]
}

fn curve_sig(c: Option<&Curve3>, r: Interval, ends: (Point3, Point3)) -> Sig {
    let (kind, params) = match c {
        Some(Curve3::Line { origin, dir }) => {
            let d = line_dir(v3_vec(dir.get()));
            let p = foot(v3(*origin), d);
            (0, vec![d[0], d[1], d[2], p[0], p[1], p[2]])
        }
        Some(Curve3::Circle { frame, radius }) => {
            let d = line_dir(v3_vec(frame.z.get()));
            let o = v3(frame.origin);
            (1, vec![d[0], d[1], d[2], o[0], o[1], o[2], *radius])
        }
        Some(Curve3::Ellipse { frame, a, b }) => {
            let d = line_dir(v3_vec(frame.z.get()));
            let o = v3(frame.origin);
            (2, vec![d[0], d[1], d[2], o[0], o[1], o[2], *a, *b])
        }
        _ => (3, Vec::new()),
    };
    let pts = match c {
        Some(c) => curve_points(c, r),
        None => vec![ends.0, ends.1],
    };
    Sig {
        kind,
        params,
        bounds: bounds_of(pts.into_iter()),
    }
}

/// Signatures of a body's faces and edges (or wire curves), by index.
struct BodySigs {
    faces: Vec<Sig>,
    /// The number of each face in its id ([`BrepBody::pick_id`]).
    face_ids: Vec<u32>,
    edges: Vec<Sig>,
    /// The number of each edge in its id: all of them, or the borders of the
    /// regions of a mesh, which are the ones a user can pick.
    edge_ids: Vec<u32>,
    mesh: bool,
    /// Names the file gives (not derived ones), by index.
    face_names: Vec<Option<String>>,
    edge_names: Vec<Option<String>>,
    name: String,
    tol: f64,
}

fn sigs(b: &SetupBody) -> BodySigs {
    match &b.geom {
        BodyGeom::Brep(x) => {
            let edge_ids: Vec<u32> = if x.from_mesh {
                let border = border_edges(x);
                (0..).zip(border).filter(|e| e.1).map(|e| e.0).collect()
            } else {
                (0..x.edges.len() as u32).collect()
            };
            BodySigs {
                faces: x.pick_faces().map(|f| face_sig(x, &f)).collect(),
                face_ids: x.pick_faces().map(|f| f.id).collect(),
                edges: edge_ids
                    .iter()
                    .map(|&e| {
                        let e = &x.edges[e as usize];
                        let ends = (x.vertices[e.v0 as usize].p, x.vertices[e.v1 as usize].p);
                        curve_sig(e.curve.map(|c| &x.curves[c as usize]), e.range, ends)
                    })
                    .collect(),
                face_names: (0..x.faces.len() as u32)
                    .map(|f| x.names.face(f).map(|n| n.name.clone()))
                    .collect(),
                edge_names: edge_ids
                    .iter()
                    .map(|&e| {
                        x.names
                            .edge(e)
                            .filter(|n| !n.derived)
                            .map(|n| n.name.clone())
                    })
                    .collect(),
                name: x.name.clone(),
                tol: if x.from_mesh {
                    MESH_TOL
                } else {
                    x.tol_model.max(1e-6)
                },
                edge_ids,
                mesh: x.from_mesh,
            }
        }
        BodyGeom::Wire(w) => BodySigs {
            face_names: Vec::new(),
            edge_names: Vec::new(),
            faces: Vec::new(),
            face_ids: Vec::new(),
            edges: w
                .curves
                .iter()
                .map(|c| {
                    let ends = (c.curve.eval(c.range.lo), c.curve.eval(c.range.hi));
                    curve_sig(Some(&c.curve), c.range, ends)
                })
                .collect(),
            name: w.name.clone(),
            edge_ids: (0..w.curves.len() as u32).collect(),
            mesh: false,
            tol: w.tol_model.max(1e-6),
        },
    }
}

/// Matches entities of one list: `old[i]` → `new[j]`, by name (where
/// both name the entity; names are unique in a body), then three passes.
/// `hashes` are the numbers of mesh regions: an equal one is the same region.
fn match_list(
    old: &[Sig],
    new: &[Sig],
    names: (&[Option<String>], &[Option<String>]),
    hashes: Option<(&[u32], &[u32])>,
    same_ids: bool,
    tol: f64,
) -> Vec<Option<(usize, MatchedBy)>> {
    let mut out = vec![None; old.len()];
    let mut taken = vec![false; new.len()];
    if let Some((a, b)) = hashes {
        let at: BTreeMap<u32, usize> = b.iter().enumerate().map(|(j, h)| (*h, j)).collect();
        for (i, h) in a.iter().enumerate() {
            if let Some(&j) = at.get(h) {
                out[i] = Some((j, MatchedBy::Id));
                taken[j] = true;
            }
        }
    }
    for (i, n) in names.0.iter().enumerate().take(old.len()) {
        let Some(n) = n else { continue };
        if let Some(j) = (0..new.len())
            .find(|&j| !taken[j] && names.1.get(j).and_then(Option::as_ref) == Some(n))
        {
            out[i] = Some((j, MatchedBy::Name));
            taken[j] = true;
        }
    }
    if same_ids {
        for (i, s) in old.iter().enumerate() {
            if out[i].is_none()
                && let Some(n) = new.get(i)
                && !taken[i]
                && s.same(n, tol)
            {
                out[i] = Some((i, MatchedBy::Id));
                taken[i] = true;
            }
        }
    }
    for (i, s) in old.iter().enumerate() {
        if out[i].is_some() {
            continue;
        }
        if let Some(j) = (0..new.len()).find(|&j| !taken[j] && s.same(&new[j], tol)) {
            out[i] = Some((j, MatchedBy::Signature));
            taken[j] = true;
        }
    }
    for (i, s) in old.iter().enumerate() {
        if out[i].is_some() {
            continue;
        }
        let c: Vec<usize> = (0..new.len())
            .filter(|&j| !taken[j] && s.same_shape(&new[j], tol))
            .collect();
        // Unique among the new candidates, and no other old entity with
        // the same shape is left waiting for it.
        let rivals = old
            .iter()
            .enumerate()
            .filter(|(k, o)| *k != i && out[*k].is_none() && o.same_shape(s, tol))
            .count();
        if let [j] = c[..]
            && rivals == 0
        {
            out[i] = Some((j, MatchedBy::Surface));
            taken[j] = true;
        }
    }
    out
}

/// Matches the bodies of a source before and after re-import.
pub fn match_bodies(old: &[SetupBody], new: &[SetupBody]) -> Matching {
    let old_s: Vec<BodySigs> = old.iter().map(sigs).collect();
    let new_s: Vec<BodySigs> = new.iter().map(sigs).collect();
    let mut taken = vec![false; new.len()];
    let mut pairs: Vec<(usize, usize, MatchedBy)> = Vec::new();
    // Mesh bodies are numbered in the order of the file: the one with the
    // most regions in common, as long as there is one.
    for (i, os) in old_s.iter().enumerate().filter(|x| x.1.mesh) {
        let ids: std::collections::BTreeSet<u32> = os.face_ids.iter().copied().collect();
        let best = (0..new.len())
            .filter(|&j| !taken[j] && new_s[j].mesh)
            .map(|j| {
                let n = new_s[j].face_ids.iter().filter(|f| ids.contains(f));
                (n.count(), old[i].id == new[j].id, std::cmp::Reverse(j))
            })
            .max();
        if let Some((n, _, std::cmp::Reverse(j))) = best
            && n > 0
        {
            taken[j] = true;
            let by = if old[i].id == new[j].id {
                MatchedBy::Id
            } else {
                MatchedBy::Signature
            };
            pairs.push((i, j, by));
        }
    }
    // Bodies: same id and name, then a unique same name, then most faces in
    // common. The id alone is only an order in a drawing or a mesh.
    let one_mesh = old.len() == 1 && new.len() == 1;
    for (i, b) in old.iter().enumerate() {
        if pairs.iter().any(|p| p.0 == i) {
            continue;
        }
        if let Some(j) = new.iter().position(|n| n.id == b.id)
            && !taken[j]
            && old_s[i].name == new_s[j].name
            && (!old_s[i].mesh || one_mesh)
        {
            taken[j] = true;
            pairs.push((i, j, MatchedBy::Id));
        }
    }
    for (i, os) in old_s.iter().enumerate() {
        if pairs.iter().any(|p| p.0 == i) || os.name.is_empty() {
            continue;
        }
        let c: Vec<usize> = (0..new.len())
            .filter(|&j| !taken[j] && new_s[j].name == os.name)
            .collect();
        if let [j] = c[..] {
            taken[j] = true;
            pairs.push((i, j, MatchedBy::Name));
        }
    }
    for (i, os) in old_s.iter().enumerate() {
        if pairs.iter().any(|p| p.0 == i) {
            continue;
        }
        let best = (0..new.len())
            .filter(|&j| !taken[j])
            .map(|j| {
                let tol = os.tol.max(new_s[j].tol);
                let n = os
                    .faces
                    .iter()
                    .chain(&os.edges)
                    .filter(|s| {
                        new_s[j]
                            .faces
                            .iter()
                            .chain(&new_s[j].edges)
                            .any(|t| s.same(t, tol))
                    })
                    .count();
                (n, std::cmp::Reverse(j))
            })
            .max();
        if let Some((n, std::cmp::Reverse(j))) = best
            && n > 0
        {
            taken[j] = true;
            pairs.push((i, j, MatchedBy::Signature));
        }
    }
    let mut m = Matching::default();
    for (i, j, by) in pairs {
        let (ob, nb) = (&old[i], &new[j]);
        m.ids.insert(ob.id.clone(), (nb.id.clone(), by));
        let tol = old_s[i].tol.max(new_s[j].tol);
        let same = ob.id == nb.id;
        let names = (&old_s[i].face_names[..], &new_s[j].face_names[..]);
        let hashes = (old_s[i].mesh && new_s[j].mesh)
            .then(|| (&old_s[i].face_ids[..], &new_s[j].face_ids[..]));
        let same_faces = same && hashes.is_none();
        for (k, r) in match_list(
            &old_s[i].faces,
            &new_s[j].faces,
            names,
            hashes,
            same_faces,
            tol,
        )
        .into_iter()
        .enumerate()
        {
            if let Some((l, by)) = r {
                let (o, n) = (old_s[i].face_ids[k], new_s[j].face_ids[l]);
                m.ids.insert(face_id(&ob.id, o), (face_id(&nb.id, n), by));
            }
        }
        let names = (&old_s[i].edge_names[..], &new_s[j].edge_names[..]);
        for (k, r) in match_list(&old_s[i].edges, &new_s[j].edges, names, None, same, tol)
            .into_iter()
            .enumerate()
        {
            if let Some((l, by)) = r {
                let (o, n) = (old_s[i].edge_ids[k], new_s[j].edge_ids[l]);
                m.ids.insert(edge_id(&ob.id, o), (edge_id(&nb.id, n), by));
            }
        }
    }
    m
}

/// The corner of `new` that corner `id` of `old` is now, by the matching `m`
/// of their faces (D20 §4.2):
///
/// 1. Where a name moved one of the faces that meet there: the one corner
///    where the same faces meet, and no other one. Fewer than three faces do
///    not say where along their edge a corner is.
/// 2. Where no face moved: the one corner at the same place. Every face that
///    is matched must meet there too.
///
/// `None` in every other case: a height that is tied to the corner has to be
/// chosen again.
pub fn follow_corner(
    old: &[SetupBody],
    new: &[SetupBody],
    m: &Matching,
    id: &str,
) -> Option<(String, MatchedBy)> {
    let (part, body, number) = names::split_pick(id)?;
    if part != Part::Corner {
        return None;
    }
    let a = names::brep(old, &body)?;
    let v = a.pick_corner(number)?;
    let new_body = m.new_id(&body)?;
    let b = names::brep(new, new_body)?;
    let faces = a.corner_faces(v);
    let mut now = Vec::new();
    let mut moved = false;
    for f in &faces {
        let Some((to, by)) = m.ids.get(&face_id(&body, *f)) else {
            continue;
        };
        let (_, to_body, to) = names::split_pick(to)?;
        if to_body != new_body {
            return None;
        }
        if *by == MatchedBy::Name {
            // A name that the file is not sure of moves nothing.
            let name = a.names.face(*f).filter(|n| n.exact)?;
            if names::find_exactly(b, Part::Face, &name.name) != Some(to) {
                return None;
            }
            moved = true;
        }
        now.push(to);
    }
    now.sort_unstable();
    if moved {
        let whole = now.len() == faces.len() && faces.len() >= 3;
        if !whole || a.corners_between(&faces)[..] != [v] {
            return None;
        }
        return match b.corners_between(&now)[..] {
            [w] => Some((vertex_id(new_body, b.corner_id(w)), MatchedBy::Name)),
            _ => None,
        };
    }
    let (p, tol) = (a.vertices[v as usize].p, MESH_TOL);
    let here: Vec<u32> = (0..b.vertices.len() as u32)
        .filter(|w| b.vertices[*w as usize].p.distance(p) <= tol)
        .collect();
    let [w] = here[..] else { return None };
    let meet = b.corner_faces(w);
    now.iter()
        .all(|f| meet.contains(f))
        .then(|| (vertex_id(new_body, b.corner_id(w)), MatchedBy::Signature))
}

/// Whether two boxes have a point in common, a flat one within rounding.
fn meet(a: &Aabb3, b: &Aabb3) -> bool {
    let (al, ah, bl, bh) = (v3(a.min), v3(a.max), v3(b.min), v3(b.max));
    (0..3).all(|i| al[i] <= bh[i] + MESH_TOL && bl[i] <= ah[i] + MESH_TOL)
}

/// Whether a height that is tied to `id` of `old` may go on with `to` of
/// `new`, which the matching found `by`: only where that is the same thing
/// beyond doubt.
pub(crate) fn height_may_follow(
    old: &[SetupBody],
    new: &[SetupBody],
    id: &str,
    to: &str,
    by: MatchedBy,
) -> bool {
    match by {
        MatchedBy::Id | MatchedBy::Signature => true,
        // The same plane, but perhaps the floor of another pocket.
        MatchedBy::Surface => match (names::bounds(old, id), names::bounds(new, to)) {
            (Some(a), Some(b)) => meet(&a, &b),
            _ => false,
        },
        MatchedBy::Name => {
            let Some((part, body, i)) = names::split_pick(to) else {
                return false;
            };
            let name = names::height_name(old, id);
            let b = names::brep(new, &body);
            // A corner is matched by the names of its faces already.
            part == Part::Corner
                || matches!((name, b), (Some(n), Some(b))
                    if names::find_exactly(b, part, &n) == Some(i))
        }
        // That is how another pick was found, perhaps with less care.
        MatchedBy::Print => false,
    }
}

/// A selection whose entity was not found in the new file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Unmatched {
    /// The toolpath or Setup that holds the selection.
    pub owner: String,
    /// Where: `geometry.drive_faces`, `orientation`, …
    pub field: String,
    pub id: String,
}

/// How one named toolpath pick was found in the new file (spec 03 §3.5
/// item 4).
#[derive(Clone, PartialEq, Debug)]
pub struct PickReport {
    /// The toolpath.
    pub owner: String,
    /// The selection field, `geometry.drive_faces`, …
    pub field: String,
    /// The pick's id before the update.
    pub id: String,
    /// The toolpath's name, for the report.
    pub owner_name: String,
    /// The name it is found by.
    pub name: String,
    pub outcome: crate::names::Outcome,
    /// Its ids after the update: one, several for a split, the old id
    /// for a missing pick.
    pub ids: Vec<String>,
    /// Where the entity was (middle of its box), for a missing pick.
    pub at: Option<[f64; 3]>,
}

impl PickReport {
    /// `face`, `edge` or `corner`.
    pub fn what(&self) -> &'static str {
        crate::names::what(&self.id)
    }

    /// The outcome in plain words, as the update report shows it (the
    /// window has the same words in its message catalog).
    pub fn text(&self) -> String {
        use crate::names::Outcome as O;
        let (w, n) = (self.what(), &self.name);
        match self.outcome {
            O::Exact => format!("the {w} `{n}` was found by its name"),
            O::Merged => {
                format!("the {w} `{n}` merged into another {w}; the pick follows it")
            }
            O::Split => format!(
                "the {w} `{n}` is now {} pieces; the pick uses all of them, check what the toolpath cuts",
                self.ids.len()
            ),
            O::ByGeometry => {
                format!("the {w} `{n}` was found by its shape only; check this toolpath")
            }
            O::Missing => {
                let place = self.at.map_or_else(String::new, |p| {
                    format!(", last at ({:.1}, {:.1}, {:.1}) mm", p[0], p[1], p[2])
                });
                format!(
                    "the {w} `{n}` is not in the model any more{place}; the toolpath is broken until you pick it again"
                )
            }
        }
    }

    /// One line of the update report: outcome, toolpath, field and words.
    pub fn line(&self) -> String {
        format!(
            "{:<11} {} \"{}\" ({}): {}",
            self.outcome.as_str(),
            self.owner,
            self.owner_name,
            self.field,
            self.text()
        )
    }
}

/// The outcome of a re-import.
#[derive(Clone, PartialEq, Debug)]
pub struct ReimportReport {
    pub source: String,
    /// The source's file, as the project names it.
    pub path: String,
    /// The linked design's revision before and after, for a linked model.
    pub revision_before: Option<String>,
    pub revision: Option<String>,
    /// The file's hash did not change.
    pub unchanged: bool,
    pub matching: Matching,
    /// Kept in the project and reported (spec 03 §3.5).
    pub unmatched: Vec<Unmatched>,
    /// Every named toolpath pick of the source, with its outcome.
    pub picks: Vec<PickReport>,
    /// Import findings for the new file and one warning per unmatched
    /// selection.
    pub diagnostics: Vec<fluut_model::Diagnostic>,
}

impl ReimportReport {
    /// Toolpaths left broken: a named pick is missing.
    pub fn broken(&self) -> Vec<&str> {
        let mut v: Vec<&str> = self
            .picks
            .iter()
            .filter(|p| p.outcome == crate::names::Outcome::Missing)
            .map(|p| p.owner.as_str())
            .collect();
        v.dedup();
        v
    }

    /// The findings the report's own lines do not say: not about a named
    /// pick and not an unmatched selection.
    pub fn other_diagnostics(&self) -> Vec<fluut_model::Diagnostic> {
        self.diagnostics
            .iter()
            .filter(|d| d.code.split('.').nth(1) != Some("pick") && !d.code.ends_with(".unmatched"))
            .cloned()
            .collect()
    }

    /// How many picks had each outcome, in outcome order, leaving out the
    /// outcomes no pick had.
    pub fn counts(&self) -> Vec<(crate::names::Outcome, usize)> {
        use crate::names::Outcome as O;
        [O::Exact, O::Merged, O::Split, O::ByGeometry, O::Missing]
            .into_iter()
            .map(|o| (o, self.picks.iter().filter(|p| p.outcome == o).count()))
            .filter(|(_, n)| *n > 0)
            .collect()
    }

    /// The update report as text: a heading, one line per named pick and
    /// a summary (`fluut model update`, the script's `text`).
    pub fn text(&self) -> String {
        let mut out: Vec<String> = Vec::new();
        out.push(match (&self.revision_before, &self.revision) {
            (Some(a), Some(b)) if a != b => {
                format!("{} {}: revision {a} -> {b}", self.source, self.path)
            }
            (_, Some(b)) => format!("{} {}: revision {b}", self.source, self.path),
            _ => format!("{} {}", self.source, self.path),
        });
        if self.unchanged {
            out.push("  the file has not changed".into());
        }
        out.extend(self.picks.iter().map(|p| format!("  {}", p.line())));
        out.extend(self.unmatched.iter().map(|u| {
            format!(
                "  unmatched   {} ({}): `{}` is not in the new file; the selection is kept",
                u.owner, u.field, u.id
            )
        }));
        if self.picks.is_empty() {
            out.push("  no named picks".into());
        } else {
            let counts: Vec<String> = self
                .counts()
                .iter()
                .map(|(o, n)| format!("{n} {}", o.as_str()))
                .collect();
            let broken = self.broken().len();
            out.push(format!(
                "  {} picks: {}; {} toolpath{} broken",
                self.picks.len(),
                counts.join(", "),
                broken,
                if broken == 1 { "" } else { "s" }
            ));
        }
        let mut text = out.join("\n");
        text.push('\n');
        text
    }
}

/// Every entity id the project refers to, with its owner and field.
pub fn references(p: &fluut_model::project::Project) -> Vec<Unmatched> {
    let picks = fluut_model::picks::picks(p).into_iter();
    picks
        .map(|k| Unmatched {
            owner: k.owner,
            field: k.field,
            id: k.id,
        })
        .collect()
}

/// Whether `id` names a body of `bodies` or one of their faces, edges or
/// corners.
pub fn belongs(id: &str, bodies: &[SetupBody]) -> bool {
    let of = crate::prints::body_of(id);
    of.is_some_and(|body| bodies.iter().any(|b| b.id == body))
}
