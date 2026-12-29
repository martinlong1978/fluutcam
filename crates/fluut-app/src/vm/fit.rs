// SPDX-License-Identifier: MIT OR Apache-2.0

//! What **Show fit** says of an inlay (#147): the gaps in numbers, or what is
//! missing to show them.

use super::inspector::{display, num_with_unit};
use crate::session::Snapshot;
use crate::text::{data, diagnostic, tr, tr_args};
use fluut_core::{Contact, InlayFit, SectionPoint};
use fluut_model::FieldKind;
use fluut_model::project::{DisplayUnit, Half};
use std::sync::Arc;

#[derive(Clone, PartialEq, Debug)]
pub enum FitState {
    Ready(Arc<InlayFit>),
    /// What is wrong with the inlay: it cannot be cut.
    Wrong(Vec<String>),
    /// Both halves are simulated, and not put together yet.
    Waiting,
    /// No current simulation of both halves; those of `sheets` give it.
    Missing {
        text: String,
        sheets: Vec<String>,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub struct GapRow {
    pub label: String,
    pub smallest: String,
    pub largest: String,
}

#[derive(Clone, PartialEq, Debug)]
pub struct FitVm {
    pub title: String,
    pub state: FitState,
    pub verdict: String,
    pub rows: Vec<GapRow>,
    /// How exact the simulation is.
    pub exact: String,
    /// The symbol of the unit of lengths, and how many mm it is.
    pub length: (Option<&'static str>, f64),
    units: DisplayUnit,
}

impl FitVm {
    /// `seen`: a fit has shown before, so one that is missing is out of date.
    pub fn new(s: &Snapshot, inlay: &str, seen: bool) -> Option<FitVm> {
        let i = s.project.inlay(inlay)?;
        let units = s.project.units;
        let mut out = FitVm {
            title: tr_args("inlay-fit-title", &[("name", &data(i.title()))]),
            state: FitState::Wrong(Vec::new()),
            verdict: String::new(),
            rows: Vec::new(),
            exact: String::new(),
            length: display(FieldKind::Length, units),
            units,
        };
        let wrong = fluut_core::inlay::errors(&s.project, &s.tools, i);
        let mut wrong: Vec<String> = wrong.iter().map(diagnostic).collect();
        let mut sheets: Vec<String> = Vec::new();
        for h in Half::ALL {
            match &i.half(h).setup {
                Some(x) if !sheets.contains(x) => sheets.push(x.clone()),
                Some(_) => {}
                None => {
                    let half = super::tree::half_text(h);
                    wrong.push(tr_args("inlay-fit-no-sheet", &[("half", &half)]));
                }
            }
        }
        if !wrong.is_empty() {
            out.state = FitState::Wrong(wrong);
            return Some(out);
        }
        match s.fits.get(inlay) {
            Some(Ok(f)) => {
                out.verdict = out.verdict_of(f);
                out.rows = out.rows_of(f);
                let error = out.mm(f.error);
                out.exact = tr_args("inlay-fit-exact", &[("error", &error)]);
                out.state = FitState::Ready(f.clone());
            }
            Some(Err(why)) => {
                out.state = FitState::Wrong(why.iter().map(diagnostic).collect());
            }
            None if sheets.iter().all(|x| s.sims.contains_key(x)) => {
                out.state = FitState::Waiting;
            }
            None => {
                let id = if seen {
                    "inlay-fit-stale"
                } else {
                    "inlay-fit-missing"
                };
                let text = tr(id);
                out.state = FitState::Missing { text, sheets };
            }
        }
        Some(out)
    }

    /// A length, to a hundredth of a millimetre or a thousandth of an inch.
    fn mm(&self, v: f64) -> String {
        let parts = if self.units == DisplayUnit::Mm {
            100.0
        } else {
            1000.0
        };
        let v = (v / self.length.1 * parts).round() / parts;
        // No minus before a zero.
        num_with_unit(v * self.length.1 + 0.0, FieldKind::Length, self.units)
    }

    fn verdict_of(&self, f: &InlayFit) -> String {
        if f.fits() {
            return tr("inlay-fit-fits");
        }
        let depth = self.mm(f.overlap);
        tr_args("inlay-fit-overlaps", &[("overlap", &depth)])
    }

    fn rows_of(&self, f: &InlayFit) -> Vec<GapRow> {
        let row = |label: &str, g: Option<[f64; 2]>| {
            let none = || tr("inlay-fit-none");
            GapRow {
                label: tr(label),
                smallest: g.map_or_else(none, |g| self.mm(g[0])),
                largest: g.map_or_else(none, |g| self.mm(g[1])),
            }
        };
        vec![
            row("inlay-glue-gap", f.glue_gap),
            row("inlay-surface-gap", f.surface_gap),
            row("inlay-fit-walls", Some([-f.overlap, f.wall_gap])),
        ]
    }

    /// The gap at a place of the section, in words.
    pub fn at(&self, f: &InlayFit, along: usize, q: &SectionPoint) -> String {
        let contact = tr(match f.contact(q.gap()) {
            Contact::Touching => "inlay-fit-touching",
            Contact::Gap => "inlay-fit-gap",
            Contact::Overlap => "inlay-fit-overlap",
        });
        tr_args(
            "inlay-fit-at",
            &[
                ("axis", ["X", "Y"][along]),
                ("at", &self.mm(q.at)),
                ("contact", &contact),
                ("depth", &self.mm(q.gap())),
                ("across", &self.mm(q.gap() * f.tan)),
            ],
        )
    }
}
