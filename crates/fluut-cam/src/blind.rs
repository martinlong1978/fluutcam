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

use crate::cutter::trim::{Trim, TrimError};
use crate::cutter::{BlindFace, BuildOptions};
use crate::drive::face_open;
use crate::geometry::{BodyGeom, SetupGeometry, face_id};
use fluut_geom::{Affine, Point3};
use fluut_model::Diagnostic;
use fluut_topo::BrepBody;
use rayon::prelude::*;
use std::fmt;

/// Faces named in the message; the others are counted.
const NAMED: usize = 3;

/// The faces of a Setup that a query needs and cannot see. Never empty.
#[derive(Clone, PartialEq, Debug)]
pub struct BlindFaces {
    /// The id of each face as the user picks it, a place on it, and why.
    faces: Vec<(String, Point3, TrimError)>,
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
        let mut faces: Vec<(String, Point3, TrimError)> = Vec::new();
        for f in found {
            let name = face_id(id, body.pick_id(f.face));
            // A pick on a mesh is many faces.
            if faces.last().is_none_or(|x| x.0 != name) {
                faces.push((name, f.at, f.why));
            }
        }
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
            f.1 = m.apply_point(f.1);
        }
        self
    }

    /// Those `apart` picks by id, and the others.
    pub fn split(self, apart: impl Fn(&str) -> bool) -> [Option<BlindFaces>; 2] {
        let (a, b): (Vec<_>, Vec<_>) = self.faces.into_iter().partition(|f| apart(&f.0));
        [a, b].map(|faces| (!faces.is_empty()).then_some(BlindFaces { faces }))
    }

    /// Each face as its id and a place on it.
    pub fn places(&self) -> impl Iterator<Item = (&str, Point3)> {
        self.faces.iter().map(|f| (f.0.as_str(), f.1))
    }

    /// The error `cam.geometry.face_unusable`, or `cam.geometry.face_open` if
    /// gaps in the edges are all that is wrong.
    pub fn diagnostic(&self) -> Diagnostic {
        if self.faces.iter().all(|f| matches!(f.2, TrimError::Open(_))) {
            return face_open(&self.faces[0].0, self.faces[0].1);
        }
        Diagnostic::error(
            "cam.geometry.face_unusable",
            format!("{self}, so a tool would cut through it: repair the model"),
        )
    }

    /// The warning `cam.geometry.face_unchecked`, for faces the user left out
    /// of the toolpath: the cutter may touch them, but the holder may not, and
    /// their edges are all that is known of how high they are.
    pub fn unchecked(&self) -> Diagnostic {
        Diagnostic::warning(
            "cam.geometry.face_unchecked",
            format!("{self}, so the holder and shank are checked against its edges only"),
        )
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
        for (i, (id, p, why)) in self.faces.iter().take(NAMED).enumerate() {
            if i > 0 {
                f.write_str("; ")?;
            }
            let (x, y, z) = (p.x(), p.y(), p.z());
            write!(f, "face `{id}` at ({x:.3}, {y:.3}, {z:.3}): {why}")?;
        }
        match self.faces.len().saturating_sub(NAMED) {
            0 => Ok(()),
            n => write!(f, "; and {n} more"),
        }
    }
}

/// Whether every face of `g` can be seen. For work that needs the faces without
/// a query, or that may turn out to need none: how far the model reaches
/// depends on its faces too.
///
/// # Errors
/// The faces that cannot be seen.
pub fn check(g: &SetupGeometry) -> Result<(), BlindFaces> {
    let chord = BuildOptions::default().trim_chord;
    let mut all = None;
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
