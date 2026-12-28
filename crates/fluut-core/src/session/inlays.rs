// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a session has to look at of inlays (D19 §4.6) beside their single
//! toolpaths: whether a half spoils another one on the same Sheet, and halves
//! that are on none.

use super::{JobReport, JobState, Session};
use crate::artwork::{on_sheet, picked};
use crate::frame::SetupFrame;
use crate::plan::Divided;
use fluut_cam::Region2;
use fluut_cam::strategy::{Fit, InlayCut, Step, artwork_region};
use fluut_model::Diagnostic;
use fluut_model::project::{Half, half_id, half_of};
use fluut_model::setup::{ResolvedSetup, resolve_all};
use std::collections::BTreeMap;

/// The codes of [`Session::inlay_notes`] that look at more than one half. A
/// report may have one from before the last edit: ask that function.
pub const INLAY_CHECKS: [&str; 2] = ["inlay.overlap", "inlay.half.missing"];

/// Of the regions that are compared here, mm.
const TOL: f64 = 0.01;

/// A half where it lies.
struct Lies {
    row: String,
    half: Half,
    /// The parts that cut it.
    parts: Vec<String>,
    /// The edge of the hole, or of the plug.
    shape: Region2,
    /// Up to where the surface is cut.
    cut: Region2,
}

impl Lies {
    /// Where the two spoil each other. Two plugs can have one floor round
    /// both of them, but none can stand on the floor or in a hole of the
    /// other.
    fn meets(&self, o: &Lies) -> Region2 {
        if self.half == Half::Plug && o.half == Half::Plug {
            let a = self.cut.intersect(&o.shape);
            return if a.is_empty() {
                o.cut.intersect(&self.shape)
            } else {
                a
            };
        }
        self.cut.intersect(&o.cut)
    }
}

/// Up to where the surface is cut for `half` of an inlay with this `shape`.
fn reach(fit: &Fit, border: f64, half: Half, shape: &Region2) -> Region2 {
    match half {
        Half::Pocket => shape.clone(),
        // The V tool goes along the border with its tip at the floor.
        Half::Plug => shape.offset(border + fit.plug_depth() * fit.tan),
    }
}

impl Session {
    /// What is wrong with the inlays of the project as it is now, without a
    /// calculation: errors on the parts in `divided`, and the warnings about
    /// halves on no Sheet, which are on no toolpath.
    pub fn inlay_notes(&self, divided: &Divided) -> Vec<Diagnostic> {
        if self.project.inlays.is_empty() {
            return Vec::new();
        }
        let made = divided.project().setups.iter().flat_map(|s| &s.toolpaths);
        let own = made.filter_map(|t| Some((t, divided.part(&t.id)?)));
        let mut out: Vec<Diagnostic> = own
            .flat_map(|(t, part)| part.errors.iter().map(|d| d.clone().on(&t.id)))
            .collect();
        let resolved = resolve_all(divided.project());
        let meeting = self.halves_that_meet(divided, &resolved);
        out.extend(meeting.into_values().flatten());
        out.extend(
            crate::inlay::missing(&self.project)
                .into_iter()
                .map(|m| m.1),
        );
        out
    }

    /// The error `inlay.overlap` for each part of a half that cuts into
    /// another half on its Sheet, by the id of the part. An error of a curve
    /// is left to the calculation.
    pub(super) fn halves_that_meet(
        &self,
        divided: &Divided,
        resolved: &[Result<ResolvedSetup, Diagnostic>],
    ) -> BTreeMap<String, Vec<Diagnostic>> {
        let mut out: BTreeMap<String, Vec<Diagnostic>> = BTreeMap::new();
        let p = divided.project();
        for (s, r) in p.setups.iter().zip(resolved) {
            // The V tool's part of each half, which has its numbers.
            let mut halves: Vec<(String, Half, &str, InlayCut)> = Vec::new();
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                let cut = divided.part(&t.id).and_then(|x| x.inlay);
                let of = half_of(&t.id);
                if let (Some(c), Some((i, h))) = (cut, of)
                    && c.step != Step::Ridge
                    && halves.iter().all(|x| x.0 != half_id(i, h))
                {
                    halves.push((half_id(i, h), h, &t.id, c));
                }
            }
            let Ok(r) = r else { continue };
            if halves.len() < 2 {
                continue;
            }
            let lying = on_sheet(p, &self.store, r);
            let Ok(frame) = SetupFrame::new(r, Vec::new()) else {
                continue;
            };
            let lies = |(row, half, t, c): &(String, Half, &str, InlayCut)| -> Option<Lies> {
                let (_, t) = p.toolpath(t)?;
                let picks = divided.picks_of(t);
                let taken = picked(&lying, picks).geometry;
                let drawn = artwork_region(&taken, &picks.params, TOL)?;
                let shape = c.fit.shape(&drawn);
                Some(Lies {
                    row: row.clone(),
                    half: *half,
                    parts: divided.parts_of(row).iter().map(|t| t.id.clone()).collect(),
                    cut: reach(&c.fit, c.border, *half, &shape),
                    shape,
                })
            };
            let all: Vec<Lies> = halves.iter().filter_map(lies).collect();
            let name = |row: &str| {
                let (i, h) = half_of(row)?;
                Some(format!(
                    "the {} of \"{}\"",
                    h.as_str(),
                    self.project.inlay(i)?.title()
                ))
            };
            for (k, a) in all.iter().enumerate() {
                for b in &all[k + 1..] {
                    let both = a.meets(b);
                    if both.area() <= TOL * TOL {
                        continue;
                    }
                    let (lo, hi) = both.bbox();
                    let at = frame.to_work.apply_point(fluut_geom::Point3::new(
                        0.5 * (lo.x() + hi.x()),
                        0.5 * (lo.y() + hi.y()),
                        0.0,
                    ));
                    let (Some(x), Some(y)) = (name(&a.row), name(&b.row)) else {
                        continue;
                    };
                    let d = Diagnostic::error(
                        "inlay.overlap",
                        format!(
                            "{x} and {y} are too close to each other on this Sheet: one cuts \
                             into the other near X{:.3} Y{:.3}. The floor round a plug goes as \
                             far as its border, and its wall is wider at the top",
                            at.x(),
                            at.y()
                        ),
                    )
                    .with_places(vec![at.0.to_array()]);
                    for part in a.parts.iter().chain(&b.parts) {
                        let own = d.clone().on(part);
                        out.entry(part.clone()).or_default().push(own);
                    }
                }
            }
        }
        out
    }

    /// The warning `inlay.half.missing`: on the other half, or on the first
    /// toolpath when neither half is on a Sheet.
    pub(super) fn add_missing_halves(&self, reports: &mut [JobReport]) {
        for (row, d) in crate::inlay::missing(&self.project) {
            let of = half_of(&row).map(|(i, h)| half_id(i, h.other()));
            let on = |r: &JobReport| r.state != JobState::Skipped;
            let mine =
                |r: &JobReport| on(r) && half_of(&r.toolpath).map(|(i, h)| half_id(i, h)) == of;
            let k = (reports.iter().position(mine)).or_else(|| reports.iter().position(on));
            if let Some(rep) = k.map(|k| &mut reports[k]) {
                let d = d.on(&rep.toolpath);
                rep.diagnostics.push(d);
            }
        }
    }
}
