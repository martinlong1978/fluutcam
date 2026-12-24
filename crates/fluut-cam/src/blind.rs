// SPDX-License-Identifier: MIT OR Apache-2.0

//! Faces that no height query can see (#165).
//!
//! A face takes part in drops through its trim, the part of its surface
//! inside its edges. Where the edges do not say which part that is, there is
//! no trim, and a tool goes through the face as if it were not there. So
//! [`QueryGeometry`](crate::cutter::QueryGeometry) and
//! [`SurfaceQuery`](crate::surface::SurfaceQuery) are not built then: they
//! return the faces instead, and the calculation stops with the error
//! `cam.geometry.face_unusable` or `cam.geometry.face_open`.
//!
//! Worse than such a face is one that is not there at all, because the
//! importer could not read it (#189): no query can miss it. The body says so
//! itself ([`BrepBody::lost`]), and the calculation stops with the error
//! `cam.geometry.body_incomplete`.

use crate::cutter::trim::{Trim, TrimError};
use crate::cutter::{BlindFace, BuildOptions};
use crate::drive::face_open;
use crate::geometry::{BodyGeom, SetupBody, SetupGeometry, face_id, lost_face_id};
use fluut_geom::{Affine, Point3};
use fluut_model::Diagnostic;
use fluut_topo::{BrepBody, Lost, LostKind};
use rayon::prelude::*;
use std::fmt;

/// Faces named in the message; the others are counted.
const NAMED: usize = 3;

/// The faces of a Setup that a query needs and cannot see. Never empty.
#[derive(Clone, PartialEq, Debug)]
pub struct BlindFaces {
    faces: Vec<Blind>,
}

#[derive(Clone, PartialEq, Debug)]
struct Blind {
    /// The id of the face as the user picks it, or of the body for another
    /// part that was lost.
    id: String,
    /// A place on it, if one is known.
    at: Option<Point3>,
    why: Why,
}

#[derive(Clone, PartialEq, Debug)]
enum Why {
    /// It is in the model, and its edges do not bound it.
    Trim(TrimError),
    /// It is not in the model: the importer could not read this part of
    /// `body`.
    Lost { body: String, part: Lost },
}

impl Blind {
    fn is_lost(&self) -> bool {
        matches!(self.why, Why::Lost { .. })
    }
}

/// Why a [`SurfaceQuery`](crate::surface::SurfaceQuery) cannot be made.
#[derive(Clone, PartialEq, Debug)]
pub enum QueryError {
    /// The cutter grown by the stock to leave is not valid.
    Cutter,
    Blind(BlindFaces),
}

impl From<BlindFaces> for QueryError {
    fn from(b: BlindFaces) -> Self {
        QueryError::Blind(b)
    }
}

impl BlindFaces {
    /// The faces `found` on body `id`, or `None` if there are none.
    pub fn of(id: &str, body: &BrepBody, found: Vec<BlindFace>) -> Option<BlindFaces> {
        let mut faces: Vec<Blind> = Vec::new();
        for f in found {
            let name = face_id(id, body.pick_id(f.face));
            // A pick on a mesh is many faces.
            if faces.last().is_none_or(|x| x.id != name) {
                faces.push(Blind {
                    id: name,
                    at: Some(f.at),
                    why: Why::Trim(f.why),
                });
            }
        }
        (!faces.is_empty()).then_some(BlindFaces { faces })
    }

    /// What the importer could not read of the bodies of `g`, or `None` if
    /// they are whole.
    pub fn lost(g: &SetupGeometry) -> Option<BlindFaces> {
        g.bodies
            .iter()
            .filter_map(BlindFaces::lost_of)
            .fold(None, |all, b| BlindFaces::join(all, Some(b)))
    }

    /// As [`BlindFaces::lost`], of one body.
    pub fn lost_of(b: &SetupBody) -> Option<BlindFaces> {
        let BodyGeom::Brep(body) = &b.geom else {
            return None;
        };
        let part = |l: &Lost| Blind {
            id: lost_face_id(&b.id, l).unwrap_or_else(|| b.id.clone()),
            at: l.at,
            why: Why::Lost {
                body: b.id.clone(),
                part: l.clone(),
            },
        };
        let faces: Vec<Blind> = body.lost.iter().map(part).collect();
        (!faces.is_empty()).then_some(BlindFaces { faces })
    }

    /// What the importer could not read of drawing `b` (#192). A toolpath on
    /// single curves of it does not need them, so [`BlindFaces::lost`] leaves
    /// them out.
    pub fn lost_curves(b: &SetupBody) -> Option<BlindFaces> {
        let BodyGeom::Wire(w) = &b.geom else {
            return None;
        };
        let part = |l: &Lost| Blind {
            id: b.id.clone(),
            at: l.at,
            why: Why::Lost {
                body: b.id.clone(),
                part: l.clone(),
            },
        };
        let faces: Vec<Blind> = w.lost.iter().map(part).collect();
        (!faces.is_empty()).then_some(BlindFaces { faces })
    }

    /// `a` and `b` together.
    pub fn join(a: Option<BlindFaces>, b: Option<BlindFaces>) -> Option<BlindFaces> {
        match (a, b) {
            (Some(mut a), Some(b)) => {
                a.faces.extend(b.faces);
                Some(a)
            }
            (a, b) => a.or(b),
        }
    }

    /// The places moved by `m`, for bodies that were moved before the query.
    #[must_use]
    pub fn moved(mut self, m: &Affine) -> BlindFaces {
        for f in &mut self.faces {
            f.at = f.at.map(|p| m.apply_point(p));
        }
        self
    }

    /// Those `apart` picks by id, and the others.
    pub fn split(self, apart: impl Fn(&str) -> bool) -> [Option<BlindFaces>; 2] {
        let (a, b): (Vec<_>, Vec<_>) = self.faces.into_iter().partition(|f| apart(&f.id));
        [a, b].map(|faces| (!faces.is_empty()).then_some(BlindFaces { faces }))
    }

    /// Each face as its id and a place on it, if one is known.
    pub fn places(&self) -> impl Iterator<Item = (&str, Option<Point3>)> {
        self.faces.iter().map(|f| (f.id.as_str(), f.at))
    }

    /// The parts that the importer lost, and the faces that are in the model
    /// but cannot be seen: what to say about them differs.
    pub fn lost_and_seen(&self) -> [Option<BlindFaces>; 2] {
        let (a, b): (Vec<_>, Vec<_>) = self.faces.iter().cloned().partition(Blind::is_lost);
        [a, b].map(|faces| (!faces.is_empty()).then_some(BlindFaces { faces }))
    }

    /// The errors `cam.geometry.body_incomplete` for what the importer lost,
    /// and `cam.geometry.face_unusable` for the other faces, or
    /// `cam.geometry.face_open` if gaps in the edges are all that is wrong.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let [lost, seen] = self.lost_and_seen();
        let lost = lost.map(|b| {
            Diagnostic::error(
                "cam.geometry.body_incomplete",
                format!("{b}, so a tool would cut through its place: repair the model"),
            )
        });
        let seen = seen.map(|b| {
            let f = &b.faces[0];
            if let Some(at) = f.at
                && b.faces
                    .iter()
                    .all(|f| matches!(f.why, Why::Trim(TrimError::Open(_))))
            {
                return face_open(&f.id, at);
            }
            Diagnostic::error(
                "cam.geometry.face_unusable",
                format!("{b}, so a tool would cut through it: repair the model"),
            )
        });
        lost.into_iter().chain(seen).collect()
    }

    /// The first of [`BlindFaces::diagnostics`], for a caller that has room
    /// for one.
    pub fn diagnostic(&self) -> Diagnostic {
        self.diagnostics().swap_remove(0)
    }

    /// The warnings `cam.geometry.face_unchecked`, for faces the user left out
    /// of the toolpath: the cutter may touch them, but the holder may not, and
    /// their edges are all that is known of how high they are.
    pub fn unchecked(&self) -> Vec<Diagnostic> {
        let [lost, seen] = self.lost_and_seen();
        let of = |b: BlindFaces, edges: &str| {
            Diagnostic::warning(
                "cam.geometry.face_unchecked",
                format!("{b}, so only {edges} count for the heights and for the holder and shank"),
            )
        };
        let lost = lost.map(|b| of(b, "the edges it shares with other faces"));
        let seen = seen.map(|b| of(b, "its edges"));
        lost.into_iter().chain(seen).collect()
    }

    /// Stops the calculation from where no error can be returned.
    /// [`calculate`](crate::calculate) turns it into the error. No panic
    /// hook runs, so no crash report is written.
    pub fn raise(self) -> ! {
        std::panic::resume_unwind(Box::new(self))
    }
}

impl fmt::Display for BlindFaces {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, Blind { id, at, why }) in self.faces.iter().take(NAMED).enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            let at = at.map_or(" at a place that is not known".to_owned(), |p| {
                format!(" at ({:.3}, {:.3}, {:.3})", p.x(), p.y(), p.z())
            });
            match why {
                Why::Trim(why) => write!(f, "face `{id}`{at}: {why}")?,
                Why::Lost { body, part } => {
                    let n = part.number;
                    write!(f, "body `{body}` ")?;
                    match part.kind {
                        LostKind::Face => write!(f, "lost face `{id}`{at}")?,
                        LostKind::Shell => write!(f, "lost shell #{n}{at}")?,
                        LostKind::Triangles => write!(f, "lost triangles from number {n} on{at}")?,
                        LostKind::Curve => write!(f, "lost a curve{at}")?,
                        LostKind::Body => write!(f, "was lost whole{at}")?,
                    }
                    write!(f, " when its file was read: {}", part.why)?;
                }
            }
        }
        match self.faces.len().saturating_sub(NAMED) {
            0 => Ok(()),
            n => write!(f, "; and {n} more"),
        }
    }
}

/// Whether every face of `g` is there and can be seen. For work without a query too: how far
/// the model reaches, and so the heights of the moves, depends on its faces.
///
/// # Errors
/// The faces that cannot be seen.
pub fn check(g: &SetupGeometry) -> Result<(), BlindFaces> {
    let chord = BuildOptions::default().trim_chord;
    let mut all = BlindFaces::lost(g);
    for b in &g.bodies {
        let BodyGeom::Brep(body) = &b.geom else {
            continue;
        };
        if body.from_mesh {
            // Triangles always have a trim.
            continue;
        }
        let found = (0..body.faces.len() as u32)
            .into_par_iter()
            .filter_map(|f| {
                let why = Trim::build(body, f, chord).err()?;
                Some(BlindFace::new(body, f, why))
            })
            .collect();
        all = BlindFaces::join(all, BlindFaces::of(&b.id, body, found));
    }
    all.map_or(Ok(()), Err)
}
