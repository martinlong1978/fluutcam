// SPDX-License-Identifier: MIT OR Apache-2.0

//! The picks of a project and their fingerprints (spec 02 §2.1, #178).
//!
//! A pick is stored by number, `e-1.5`, and a changed model file can give
//! that number to another curve. The project therefore keeps, in one place
//! for all pick fields ([`crate::project::Project::prints`]), what each pick
//! looked like when it was made: its kind, place and size. `fluut-core` makes
//! the fingerprints and compares them.

use crate::params::Params;
use crate::project::{AxisPick, Orientation, Project, Setup, StockSpec};
use serde::{Deserialize, Serialize};

/// One pick: the toolpath or Setup that holds it, the field, and the id of
/// the body, face, edge or corner. A Setup's fields are `geometry`, `orientation`
/// and `stock`; a toolpath's are parameter paths.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub struct PickKey {
    pub owner: String,
    pub field: String,
    pub id: String,
}

impl PickKey {
    /// Whether a height is tied to this pick (D20 §4). A wrong height can
    /// damage the part or the machine, so such a pick follows a changed
    /// model only to what is beyond doubt the same thing.
    pub fn is_height(&self) -> bool {
        self.field.starts_with("heights.")
    }
}

/// The fingerprint of a picked face, edge, corner, curve or body.
#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct PickPrint {
    /// `plane`, `line`, `body`, …; [`PickPrint::UNKNOWN`] when nobody knows
    /// what was picked, which fits nothing.
    pub kind: String,
    /// The geometry source it is in: a body may have another number in the
    /// changed file.
    pub source: Option<String>,
    /// The name of the body or layer, or that of a face or edge of a model
    /// with named faces.
    pub name: Option<String>,
    /// Directions as unit vectors, and angles in radians.
    pub dir: Vec<f64>,
    /// Points and lengths, mm.
    pub at: Vec<f64>,
}

impl PickPrint {
    pub const UNKNOWN: &'static str = "unknown";

    pub fn unknown() -> PickPrint {
        PickPrint {
            kind: PickPrint::UNKNOWN.to_owned(),
            ..PickPrint::default()
        }
    }

    pub fn is_unknown(&self) -> bool {
        self.kind == PickPrint::UNKNOWN
    }
}

/// A pick that gets another id.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PickMove {
    pub pick: PickKey,
    pub to: String,
}

/// The Setup's own picks as `(field, id)`; inherited ones are its parent's.
pub fn setup_picks(s: &Setup) -> Vec<(&'static str, &str)> {
    let mut out = Vec::new();
    let bodies = s.geometry.as_ref().and_then(|g| g.bodies.as_ref());
    out.extend((bodies.into_iter().flatten()).map(|b| ("geometry", b.as_str())));
    let axes: Vec<&AxisPick> = match &s.orientation {
        Some(Orientation::ThreeAxis { tool_axis, x_axis }) => vec![tool_axis, x_axis],
        Some(Orientation::Rotary {
            rotary_axis,
            a_zero_toward,
        }) => std::iter::once(rotary_axis)
            .chain(a_zero_toward.as_ref())
            .collect(),
        None => Vec::new(),
    };
    for a in axes {
        if let AxisPick::Face(id) | AxisPick::Edge(id) = a {
            out.push(("orientation", id.as_str()));
        }
    }
    if let Some(StockSpec::Body { body }) = &s.stock {
        out.push(("stock", body.as_str()));
    }
    out
}

/// Every pick of the project, in project order: each Setup's own, then
/// those of its toolpaths.
pub fn picks(p: &Project) -> Vec<PickKey> {
    let mut out = Vec::new();
    for s in &p.setups {
        out.extend(setup_picks(s).into_iter().map(|(field, id)| PickKey {
            owner: s.id.clone(),
            field: field.to_owned(),
            id: id.to_owned(),
        }));
        for t in &s.toolpaths {
            out.extend(params_picks(&t.id, &t.params));
        }
    }
    out
}

/// The picks of toolpath `owner`.
pub fn params_picks(owner: &str, params: &Params) -> Vec<PickKey> {
    (params.selections().into_iter())
        .map(|(field, sel)| PickKey {
            owner: owner.to_owned(),
            field,
            id: sel.id().to_owned(),
        })
        .collect()
}
