// SPDX-License-Identifier: MIT OR Apache-2.0

//! Heights that are tied to a face, an edge or a corner of the model (design
//! D20 §4): their Z in the work frame of the Setup, and what to say when
//! there is none.
//!
//! A wrong height can damage the part or the machine. So every way out of
//! here is a height that was measured, or an error that stops the toolpath.

use crate::linked::BrokenPick;
use crate::names::{height_name, what};
use crate::prints::places;
use crate::session::Session;
use crate::unproven::UnprovenPicks;
use fluut_cam::geometry::BodyGeom;
use fluut_cam::level::{self, NoHeight};
use fluut_geom::Affine;
use fluut_model::Diagnostic;
use fluut_model::document::Outcome;
use fluut_model::edit::{Edit, EditError};
use fluut_model::params::{HeightSpec, Params, Sel, height_toml};
use fluut_model::picks::PickKey;
use fluut_model::project::{SetupKind, StockSpec, Toolpath};
use fluut_model::setup::ResolvedSetup;
use std::collections::BTreeMap;

/// The heights that a toolpath's fields are tied to.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct TiedHeights {
    /// The Z of each pick that has one.
    pub z: BTreeMap<Sel, f64>,
    /// An error for each row whose pick has none.
    pub errors: Vec<Diagnostic>,
}

/// The rows of `params` that are tied to the model: `(field, pick)`.
pub fn tied_rows(params: &Params) -> Vec<(String, Sel)> {
    let picks = params.selections().into_iter();
    picks.filter(|(f, _)| f.starts_with("heights.")).collect()
}

/// The name of a height's row, as the user sees it.
pub(crate) fn row(field: &str) -> &str {
    match field {
        "heights.clearance" => "Clearance",
        "heights.retract" => "Retract",
        "heights.feed" => "Feed",
        "heights.top" => "Top",
        "heights.bottom" => "Bottom",
        f => f,
    }
}

impl Session {
    /// Ties the height `field` of toolpath `t` to `sel`, which the user has
    /// just pointed at, with no offset: one undo step. The pick gets its
    /// name and its fingerprint from the loaded model, also when a lost or
    /// unproven pick of that row had the same number.
    ///
    /// # Errors
    ///
    /// As [`Session::apply`].
    pub fn pick_height(&mut self, t: &str, field: &str, sel: &Sel) -> Result<Outcome, EditError> {
        let name = height_name(self.store.bodies(), sel.id());
        let value = height_toml(&HeightSpec::tied(sel.clone(), 0.0), name.as_deref());
        let set = Edit::set_toolpath_field(t, field, Some(&value));
        let key = PickKey {
            owner: t.to_owned(),
            field: field.to_owned(),
            id: sel.id().to_owned(),
        };
        let label = set.label();
        let mut edits = vec![set];
        edits.extend(
            self.print_now(sel.id())
                .map(|p| Edit::SetPrints(vec![(key, p)])),
        );
        self.apply_as_is(Edit::Group { label, edits })
    }

    /// The heights that the rows of toolpath `t` are tied to, in the work
    /// frame of its Setup `s`, in which `to_work` puts the model. Nothing in
    /// a rotary Setup, whose heights are radii, and on a Sheet, which has no
    /// model: the validation refuses a tied height there, and without a Z no
    /// calculation can use one.
    pub fn tied_heights(&self, s: &ResolvedSetup, to_work: &Affine, t: &Toolpath) -> TiedHeights {
        let mut out = TiedHeights::default();
        if matches!(s.kind, SetupKind::Rotary | SetupKind::Sheet) {
            return out;
        }
        for (field, sel) in tied_rows(&t.params) {
            match self.tied_height(s, to_work, &field, &sel) {
                Ok(z) => {
                    out.z.insert(sel, z);
                }
                Err(d) => out.errors.push(d.at(&field).on(&t.id)),
            }
        }
        out
    }

    fn tied_height(
        &self,
        s: &ResolvedSetup,
        to_work: &Affine,
        field: &str,
        sel: &Sel,
    ) -> Result<f64, Diagnostic> {
        let (row, what, id) = (row(field), what(sel.id()), sel.id());
        let missing = || {
            Diagnostic::error(
                "model.pick.missing",
                format!(
                    "{row} is tied to the {what} `{id}`, which is not in the model. Choose \
                     another reference for {row}, or tie it again"
                ),
            )
        };
        let body_id = level::body_id(sel).ok_or_else(missing)?;
        let body = self.store.bodies().find(|b| b.id == body_id);
        let body = body.ok_or_else(missing)?;
        let listed = (s.geometry.bodies.as_ref()).is_none_or(|ids| ids.contains(&body_id));
        // A body that is the stock is not machined (`SetupFrame::new`).
        let is_stock = matches!(&s.stock, Some(StockSpec::Body { body }) if *body == body_id);
        if !listed || is_stock {
            let name = match &body.geom {
                BodyGeom::Brep(b) => &b.name,
                BodyGeom::Wire(w) => &w.name,
            };
            let name = if name.is_empty() { &body_id } else { name };
            let setup = if s.name.trim().is_empty() {
                &s.id
            } else {
                &s.name
            };
            let why = if is_stock {
                "is its stock"
            } else {
                "is not in it"
            };
            return Err(Diagnostic::error(
                "param.heights.pick.body",
                format!(
                    "{row} is tied to the {what} `{id}` of the body \"{name}\", which the Setup \
                     \"{setup}\" does not machine: the body {why}. Add the body to the Setup, or \
                     tie {row} to something that the Setup machines"
                ),
            ));
        }
        level::height([body], sel, to_work).map_err(|e| match e {
            NoHeight::Missing => missing(),
            NoHeight::Slopes(z) => Diagnostic::error(
                "param.heights.pick.not_level",
                format!(
                    "{row} is tied to the {what} `{id}`, which is not level in this Setup: it \
                     goes from Z {:.3} to Z {:.3}. Tie {row} to one of its corners, or to \
                     something level",
                    z.lo, z.hi
                ),
            ),
            NoHeight::Unreadable => Diagnostic::error(
                "param.heights.pick.not_level",
                format!(
                    "{row} is tied to the {what} `{id}`, and FluutCAM cannot measure whether it \
                     is level. Tie {row} to one of its edges or corners"
                ),
            ),
        })
    }

    /// Where what the pick `k` was made of is now in the frame `to_work`, by
    /// its fingerprint: the old height, for a message.
    fn old_height(&self, k: &PickKey, to_work: &Affine) -> Option<f64> {
        let places = places(self.project.prints.get(k)?);
        let z = places.into_iter().map(|p| to_work.apply_point(p).z());
        z.reduce(f64::max).filter(|z| z.is_finite())
    }

    /// Puts the old heights into what is to be said about the lost picks of
    /// heights of a toolpath, and the height they would have now. They need
    /// the frame of the Setup, `to_work`.
    pub fn say_heights(
        &self,
        to_work: &Affine,
        broken: &mut [BrokenPick],
        unproven: &mut [UnprovenPicks],
    ) {
        let key = |owner: &str, field: &str, id: &str| PickKey {
            owner: owner.to_owned(),
            field: field.to_owned(),
            id: id.to_owned(),
        };
        for b in broken {
            let k = key(&b.toolpath, &b.field, &b.id);
            if k.is_height() {
                b.height = self.old_height(&k, to_work);
            }
        }
        for u in unproven {
            let [id] = &u.ids[..] else { continue };
            let k = key(&u.owner, &u.field, id);
            if !k.is_height() {
                continue;
            }
            u.was = self.old_height(&k, to_work);
            let params = self.project.toolpath(&u.owner).map(|(_, t)| &t.params);
            let held = params.into_iter().flat_map(tied_rows);
            let sel = held.into_iter().find(|(f, _)| *f == u.field);
            u.now = sel.and_then(|(_, s)| level::height(self.store.bodies(), &s, to_work).ok());
        }
    }
}
