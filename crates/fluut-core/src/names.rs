// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picks by name (spec 03 §3.5 item 4, D06 §5.1): finding a named face or
//! edge in a body with one of RFC 0001's outcomes, naming a pick, and
//! telling whether a pick still points at the entity it names.
//!
//! Names are opaque; the only syntax used is that of the exchange format
//! (`fluut_io_craftx::format`): pieces `<name>#[…]` and edges
//! `<face A>|<face B>`.

use fluut_cam::geometry::{BodyGeom, SetupBody, edge_id, face_id, vertex_id};
use fluut_io_craftx::format;
use fluut_topo::names::edge_faces;
use fluut_topo::{BrepBody, Names};

/// What of a body a pick names.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Part {
    Face,
    Edge,
    Corner,
}

impl Part {
    /// By the start of an id: `f-`, `e-` or `v-`.
    pub fn of(id: &str) -> Option<Part> {
        match id.get(..2)? {
            "f-" => Some(Part::Face),
            "e-" => Some(Part::Edge),
            "v-" => Some(Part::Corner),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Part::Face => "face",
            Part::Edge => "edge",
            Part::Corner => "corner",
        }
    }

    /// The id of number `i` of this part of body `body`.
    pub fn id(self, body: &str, i: u32) -> String {
        match self {
            Part::Face => face_id(body, i),
            Part::Edge => edge_id(body, i),
            Part::Corner => vertex_id(body, i),
        }
    }
}

/// The word for what pick `id` names, in messages.
pub(crate) fn what(id: &str) -> &'static str {
    Part::of(id).unwrap_or(Part::Face).as_str()
}

/// How a named pick was found in a new revision (RFC 0001 §4).
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Outcome {
    /// The name is there.
    Exact,
    /// Another face answers to the name as an alias.
    Merged,
    /// The name matched only a face marked `exact: false`.
    ByGeometry,
    /// Several pieces carry the name; the pick becomes all of them.
    Split,
    /// Nothing answers to the name: the toolpath is broken.
    Missing,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Outcome::Exact => "exact",
            Outcome::Merged => "merged",
            Outcome::ByGeometry => "by_geometry",
            Outcome::Split => "split",
            Outcome::Missing => "missing",
        }
    }
}

/// The entities a name was found on, by index into the body's faces or
/// edges, and how.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Found {
    pub outcome: Outcome,
    pub entities: Vec<u32>,
}

impl Found {
    fn missing() -> Found {
        Found {
            outcome: Outcome::Missing,
            entities: Vec::new(),
        }
    }
}

/// Finds the face named `name`: by its own name, as pieces of it, as an
/// alias, or (for the name of a piece) as the face the pieces merged back
/// into.
pub fn find_face(n: &Names, name: &str) -> Found {
    let (outcome, faces) = {
        let own = n.faces_named(name);
        let pieces = n.pieces_of(name);
        let aliased = n.faces_aliased(name);
        if !own.is_empty() {
            (Outcome::Exact, own)
        } else if pieces.len() == 1 {
            (Outcome::Exact, pieces)
        } else if pieces.len() > 1 {
            (Outcome::Split, pieces)
        } else if aliased.len() == 1 {
            (Outcome::Merged, aliased)
        } else if aliased.len() > 1 {
            (Outcome::Split, aliased)
        } else if let Some(parent) = format::piece_of(name)
            && let whole = n.faces_named(parent)
            && !whole.is_empty()
        {
            (Outcome::Merged, whole)
        } else {
            return Found::missing();
        }
    };
    let inexact = faces.iter().any(|&f| n.face(f).is_some_and(|x| !x.exact));
    let outcome = match outcome {
        Outcome::Exact | Outcome::Merged if inexact => Outcome::ByGeometry,
        o => o,
    };
    Found {
        outcome,
        entities: faces,
    }
}

/// Finds the edge named `name`: by a name the source gave it, else as the
/// edge between its two named faces, so it survives a split of one of
/// them. Where several edges lie between the two faces, `hint` (the edge
/// geometry matching found) chooses among them.
pub fn find_edge(b: &BrepBody, name: &str, hint: Option<u32>) -> Found {
    let n = &b.names;
    let given: Vec<u32> = n
        .edges_named(name)
        .into_iter()
        .filter(|&e| n.edge(e).is_some_and(|x| !x.derived))
        .collect();
    if let [e] = given[..] {
        let exact = n.edge(e).is_some_and(|x| x.exact);
        return Found {
            outcome: if exact {
                Outcome::Exact
            } else {
                Outcome::ByGeometry
            },
            entities: vec![e],
        };
    }
    let Some((a, c)) = format::edge_faces(name) else {
        return Found::missing();
    };
    let (fa, fc) = (find_face(n, a), find_face(n, c));
    if fa.outcome == Outcome::Missing || fc.outcome == Outcome::Missing {
        return Found::missing();
    }
    let edges: Vec<u32> = edge_faces(b)
        .iter()
        .enumerate()
        .filter(|(_, fs)| {
            fs.iter().any(|f| {
                fa.entities.contains(f) && fs.iter().any(|g| g != f && fc.entities.contains(g))
            })
        })
        .map(|(e, _)| e as u32)
        .collect();
    let one = |e: u32| {
        let worst = fa.outcome.max(fc.outcome);
        Found {
            outcome: if worst == Outcome::Split {
                Outcome::Exact
            } else {
                worst
            },
            entities: vec![e],
        }
    };
    match edges[..] {
        [] => Found::missing(),
        [e] => one(e),
        _ => match hint.filter(|h| edges.contains(h)) {
            Some(e) => one(e),
            None => Found {
                outcome: Outcome::Split,
                entities: edges,
            },
        },
    }
}

/// The name a pick on face `f` stores.
pub fn face_name(n: &Names, f: u32) -> Option<String> {
    n.face(f).map(|x| x.name.clone())
}

/// The name a pick on edge `e` stores: its own, or the names of its two
/// faces.
pub fn edge_name(b: &BrepBody, e: u32) -> Option<String> {
    if let Some(x) = b.names.edge(e) {
        return Some(x.name.clone());
    }
    let adj = edge_faces(b);
    let [f0, f1] = adj.get(e as usize)?[..] else {
        return None;
    };
    Some(format::edge_name(
        &b.names.face(f0)?.name,
        &b.names.face(f1)?.name,
    ))
}

/// Finds the corner where the faces that `name` lists meet. Each of them
/// must be found exactly: a corner says nothing else of itself.
pub fn find_corner(b: &BrepBody, name: &str) -> Found {
    let mut faces = Vec::new();
    for n in name.split(CORNER) {
        match find_face(&b.names, n) {
            Found {
                outcome: Outcome::Exact,
                entities,
            } if entities.len() == 1 => faces.extend(entities),
            _ => return Found::missing(),
        }
    }
    faces.sort_unstable();
    faces.dedup();
    if faces.len() < 3 {
        return Found::missing();
    }
    let entities = b.corners_between(&faces);
    Found {
        outcome: match entities.len() {
            0 => Outcome::Missing,
            1 => Outcome::Exact,
            _ => Outcome::Split,
        },
        entities,
    }
}

/// Between the names of the faces in the name of a corner, as in that of an
/// edge.
const CORNER: char = '|';

/// The name of corner `v`: those of the faces that meet there, sorted.
/// `None` where fewer than three meet: such a point can lie anywhere along
/// the edge between them.
pub fn corner_name(b: &BrepBody, v: u32) -> Option<String> {
    let mut names = Vec::new();
    for f in b.corner_faces(v) {
        names.push(b.names.face(f)?.name.as_str());
    }
    names.sort_unstable();
    (names.len() >= 3).then(|| names.join(&CORNER.to_string()))
}

/// A pick of a part of a body: `(part, body id, number)` from
/// `f-<stem>.<i>`, `e-<stem>.<i>` or `v-<stem>.<i>`.
pub fn split_pick(id: &str) -> Option<(Part, String, u32)> {
    let part = Part::of(id)?;
    let (stem, i) = id.get(2..)?.rsplit_once('.')?;
    Some((part, format!("b-{stem}"), i.parse().ok()?))
}

/// Finds `name` among the `part`s of `b`; `hint` as in [`find_edge`].
pub fn find(b: &BrepBody, part: Part, name: &str, hint: Option<u32>) -> Found {
    match part {
        Part::Face => find_face(&b.names, name),
        Part::Edge => find_edge(b, name, hint),
        Part::Corner => find_corner(b, name),
    }
}

/// The one entity that `name` is the name of beyond doubt: not one that took
/// over the name, not one piece of several, and not one that the source
/// found by its shape. What a height is tied to must be found like this
/// (D20 §7).
pub fn find_exactly(b: &BrepBody, part: Part, name: &str) -> Option<u32> {
    match find(b, part, name, None) {
        Found {
            outcome: Outcome::Exact,
            entities,
        } if entities.len() == 1 => entities.first().copied(),
        _ => None,
    }
}

/// The B-rep body `id` among `bodies`.
pub fn brep<'a>(bodies: impl IntoIterator<Item = &'a SetupBody>, id: &str) -> Option<&'a BrepBody> {
    bodies
        .into_iter()
        .find(|b| b.id == id)
        .and_then(|b| match &b.geom {
            BodyGeom::Brep(x) => Some(x),
            BodyGeom::Wire(_) => None,
        })
}

/// The name stored for pick `id` in `bodies`, if its body names it.
pub fn pick_name<'a>(bodies: impl IntoIterator<Item = &'a SetupBody>, id: &str) -> Option<String> {
    let (part, body, i) = split_pick(id)?;
    let b = brep(bodies, &body)?;
    match part {
        Part::Face => face_name(&b.names, i),
        Part::Edge => edge_name(b, i),
        // A mesh has no names, so the number is the index.
        Part::Corner => ((i as usize) < b.vertices.len())
            .then(|| corner_name(b, i))
            .flatten(),
    }
}

/// The name stored for pick `id` of a height: only one that finds this
/// entity again beyond doubt ([`find_exactly`]).
pub fn height_name<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody> + Clone,
    id: &str,
) -> Option<String> {
    let (part, body, i) = split_pick(id)?;
    let name = pick_name(bodies.clone(), id)?;
    let found = find_exactly(brep(bodies, &body)?, part, &name);
    (found == Some(i)).then_some(name)
}

/// Whether pick `id` still points at an entity that answers to `name`.
/// `None` when it cannot tell: the body is not loaded or has no names.
pub fn pick_holds<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    id: &str,
    name: &str,
) -> Option<bool> {
    let (part, body, i) = split_pick(id)?;
    let b = brep(bodies, &body)?;
    if !b.names.has_faces() {
        return None;
    }
    let count = match part {
        Part::Face => b.faces.len(),
        Part::Edge => b.edges.len(),
        Part::Corner => b.vertices.len(),
    };
    Some((i as usize) < count && find(b, part, name, Some(i)).entities.contains(&i))
}

/// As [`pick_holds`], for the pick of a height: `name` must find this entity
/// and no other ([`find_exactly`]).
pub fn height_holds<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    id: &str,
    name: &str,
) -> Option<bool> {
    let (part, body, i) = split_pick(id)?;
    let b = brep(bodies, &body)?;
    (b.names.has_faces()).then(|| find_exactly(b, part, name) == Some(i))
}

/// The box of pick `id`'s face, edge or corner.
pub fn bounds<'a>(
    bodies: impl IntoIterator<Item = &'a SetupBody>,
    id: &str,
) -> Option<fluut_geom::Aabb3> {
    let (part, body, i) = split_pick(id)?;
    let b = brep(bodies, &body)?;
    let bx = match part {
        Part::Face => {
            let boxes = b.pick_face(i)?;
            let boxes = boxes.faces.iter().map(|&f| b.face_box(f, 1e-2));
            boxes.fold(fluut_geom::Aabb3::empty(), |a, b| a.union(&b))
        }
        Part::Edge if (i as usize) < b.edges.len() => {
            fluut_geom::Aabb3::from_points(&b.edge_points(i, 1e-2))
        }
        Part::Edge => return None,
        Part::Corner => {
            let v = b.pick_corner(i)?;
            fluut_geom::Aabb3::from_points(&[b.vertices[v as usize].p])
        }
    };
    (!bx.is_empty()).then_some(bx)
}

/// The middle of the box of pick `id`'s face, edge or corner, for "where it
/// was".
pub fn place<'a>(bodies: impl IntoIterator<Item = &'a SetupBody>, id: &str) -> Option<[f64; 3]> {
    let bx = bounds(bodies, id)?;
    let (lo, hi) = (bx.min, bx.max);
    Some([
        (lo.x() + hi.x()) / 2.0,
        (lo.y() + hi.y()) / 2.0,
        (lo.z() + hi.z()) / 2.0,
    ])
}
