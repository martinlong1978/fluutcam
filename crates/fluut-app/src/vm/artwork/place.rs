// SPDX-License-Identifier: MIT OR Apache-2.0

//! The step between a drawing file and its place on a Sheet (D19 §5.3): how
//! large it is with each unit, against the size of the sheet. Nothing in the
//! project changes until the user accepts it.

use super::size_text;
use crate::jobs::DrawingRead;
use crate::session::Snapshot;
use crate::text::{data, diagnostic, tr, tr_args};
use fluut_model::project::{DisplayUnit, SetupKind};
use fluut_model::setup::resolve_setup;

/// A drawing narrower and lower than this, mm, has most likely another unit.
const TINY: f64 = 2.0;

/// A Sheet that a drawing can go on.
#[derive(Clone, PartialEq, Debug)]
pub struct OnSheet {
    pub id: String,
    pub name: String,
    /// Width and length, mm, once both are typed.
    pub size: Option<[f64; 2]>,
}

/// The Sheets of the project, in its order.
pub fn sheets(s: &Snapshot) -> Vec<OnSheet> {
    let all = s.project.setups.iter();
    all.filter_map(|st| {
        let r = resolve_setup(&s.project, &st.id).ok()?;
        (r.kind == SetupKind::Sheet).then(|| OnSheet {
            id: st.id.clone(),
            name: data(&st.name),
            size: r.sheet.and_then(|z| Some([z.width?.v, z.length?.v])),
        })
    })
    .collect()
}

/// A drawing that waits for the answer of the user.
#[derive(Clone, PartialEq, Debug)]
pub struct Placing {
    pub read: DrawingRead,
    pub sheets: Vec<OnSheet>,
    /// The Sheet it goes on: one of [`Placing::sheets`].
    pub sheet: usize,
    /// The unit of the file; `None` when the file says its own.
    pub unit: Option<&'static str>,
    /// What sizes are shown in.
    shown_in: DisplayUnit,
}

/// How a drawing goes with the sheet.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Fit {
    Fits,
    Larger,
    /// So small that the unit is most likely wrong.
    Tiny,
    /// The size of the sheet is not typed yet.
    Unknown,
    /// The drawing has no curve.
    Empty,
}

impl Placing {
    /// `None` when the project has no Sheet. The unit starts at the one that
    /// the file names, else at that of the project.
    pub fn new(s: &Snapshot, read: DrawingRead) -> Option<Placing> {
        let sheets = sheets(s);
        let sheet = sheets.iter().position(|x| x.id == read.sheet);
        let own = match s.project.units {
            DisplayUnit::Mm => "mm",
            DisplayUnit::Inch => "in",
        };
        let unit = read.look.needs_unit.then(|| {
            let first = read.look.declared;
            first.unwrap_or(own)
        });
        Some(Placing {
            sheet: sheet.or((!sheets.is_empty()).then_some(0))?,
            unit,
            shown_in: s.project.units,
            read,
            sheets,
        })
    }

    pub fn on(&self) -> &OnSheet {
        &self.sheets[self.sheet]
    }

    /// Its width and height with the unit chosen, mm.
    pub fn size(&self) -> Option<[f64; 2]> {
        match self.unit {
            Some(u) => self.read.look.size_in(u),
            None => self.read.look.size,
        }
    }

    pub fn fit(&self) -> Fit {
        // Rounding is not a warning.
        const SLACK: f64 = 1e-6;
        let Some([w, h]) = self.size() else {
            return Fit::Empty;
        };
        if w.max(h) < TINY {
            return Fit::Tiny;
        }
        match self.on().size {
            None => Fit::Unknown,
            Some([x, y]) if w > x + SLACK || h > y + SLACK => Fit::Larger,
            Some(_) => Fit::Fits,
        }
    }

    pub fn can_place(&self) -> bool {
        self.fit() != Fit::Empty
    }

    /// The units to choose from with what each makes of the size. The unit
    /// that the file names says so.
    pub fn units(&self) -> Vec<(&'static str, String)> {
        let look = &self.read.look;
        let row = |u: &'static str| {
            let size = look.size_in(u).map(|z| size_text(z, self.shown_in));
            let id = if look.declared == Some(u) {
                "place-unit-declared"
            } else {
                "place-unit"
            };
            let args = [("unit", u), ("size", &*size.unwrap_or_default())];
            (u, tr_args(id, &args))
        };
        look.units().into_iter().map(row).collect()
    }

    /// The size, or that there is none.
    pub fn size_text(&self) -> String {
        let size = self.size().map(|z| size_text(z, self.shown_in));
        size.unwrap_or_else(|| tr("artwork-empty"))
    }

    /// The size of the sheet, or that it is not typed yet.
    pub fn sheet_text(&self) -> String {
        let size = self.on().size.map(|z| size_text(z, self.shown_in));
        size.unwrap_or_else(|| tr("place-sheet-open"))
    }

    /// A sentence when there is something to look at before it is accepted.
    pub fn warning(&self) -> Option<String> {
        match self.fit() {
            Fit::Fits | Fit::Unknown => None,
            Fit::Larger => Some(tr("place-larger")),
            Fit::Tiny => Some(tr("place-tiny")),
            Fit::Empty => Some(tr("place-empty")),
        }
    }

    /// How many curves come in, and what the reader could not read.
    pub fn notes(&self) -> Vec<String> {
        let look = &self.read.look;
        let mut out = Vec::new();
        if look.hidden > 0 {
            let n = look.hidden.to_string();
            out.push(tr_args("place-hidden", &[("count", &n)]));
        }
        out.extend(look.diagnostics.iter().map(diagnostic));
        out
    }
}

/// The sheet and the drawing in the middle of it, for a picture `w` × `h`
/// with Y down: each as x, y, width and height, and how many mm a point is.
/// Both are to one scale.
pub fn picture(sheet: Option<[f64; 2]>, art: [f64; 2], w: f64, h: f64) -> (Frame, Frame, f64) {
    let room = sheet.unwrap_or(art);
    let wide = room[0].max(art[0]).max(1e-9);
    let high = room[1].max(art[1]).max(1e-9);
    let scale = (wide / w).max(high / h);
    let frame = |[x, y]: [f64; 2]| {
        let (fw, fh) = (x / scale, y / scale);
        [(w - fw) / 2.0, (h - fh) / 2.0, fw, fh]
    };
    (frame(room), frame(art), scale)
}

/// x, y, width and height.
pub type Frame = [f64; 4];
