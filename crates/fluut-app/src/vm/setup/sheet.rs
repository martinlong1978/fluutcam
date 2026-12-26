// SPDX-License-Identifier: MIT OR Apache-2.0

//! The rows that only a Sheet has (D19 §3.2, §5.2): its size, how deep a
//! tool may go into the table, and its work zero with nine places on the top
//! or on the table.
//!
//! A new Sheet has no size: a guess would be cut. Each size is an edit of
//! its own, so the Sheet is unfinished until all three are typed, and says
//! which are left (`setup.sheet.size`).

use super::{GroupVm, NO_FIELD, RowVm, RowWidget, length_row};
use crate::text::{tr, tr_args};
use fluut_model::edit::{Edit, setup_field_text};
use fluut_model::params::Num;
use fluut_model::project::{DisplayUnit, Setup, SheetAt, SheetSize, SheetZ, ZeroSpec};
use fluut_model::setup::{ResolvedSetup, default_zero};

/// The heading of the group with the size; the ribbon's Stock shows it.
pub const GROUP: &str = "setup-sheet";

/// The size of the sheet and the allowed depth below it.
pub(super) fn group(r: &ResolvedSetup, unit: DisplayUnit) -> GroupVm {
    let sizes = r.sheet.unwrap_or_default().sizes();
    let mut rows: Vec<RowVm> = SheetSize::KEYS
        .into_iter()
        .zip(sizes)
        .map(|(k, n)| {
            let label = tr(&format!("sheet-{k}"));
            length_row(format!("sheet.{k}"), label, n.map(|n| n.v), unit)
        })
        .collect();
    let through = Some(r.cut_through.v);
    let label = tr("sheet-cut-through");
    rows.push(length_row("cut_through".to_owned(), label, through, unit));
    GroupVm {
        id: GROUP,
        label: tr("setup-sheet"),
        rows,
    }
}

/// Where a Sheet has its work zero; the default for a zero of another kind,
/// which is an error of its own.
fn zero_of(r: &ResolvedSetup) -> (SheetAt, SheetZ) {
    match (r.zero.clone(), default_zero(r.kind)) {
        (ZeroSpec::Sheet { at, z }, _) | (_, ZeroSpec::Sheet { at, z }) => (at, z),
        _ => unreachable!("the default zero of a Sheet is on the sheet"),
    }
}

/// The nine places on a sheet, `(value, label)`.
pub fn places() -> Vec<(String, String)> {
    let place = |a: SheetAt| {
        let name = a.as_str();
        let id = format!("sheet-at-{}", name.replace('_', "-"));
        (name.to_owned(), tr(&id))
    };
    SheetAt::ALL.map(place).into()
}

/// The work zero: a picture of nine places, and the top or the table.
pub(super) fn zero_group(r: &ResolvedSetup) -> GroupVm {
    let (at, z) = zero_of(r);
    let row = |key: &str, label: &str, widget, value: &str| RowVm {
        key: key.to_owned(),
        label: tr(label),
        widget,
        value: value.to_owned(),
        origin: super::OriginVm::default(),
        pick: None,
        help: None,
    };
    let sides = SheetZ::ALL.map(|z| {
        let name = z.as_str();
        (name.to_owned(), tr(&format!("sheet-z-{name}")))
    });
    GroupVm {
        id: "setup-zero",
        label: tr("setup-zero"),
        rows: vec![
            row(
                "zero.place",
                "sheet-zero-place",
                RowWidget::Places(places()),
                at.as_str(),
            ),
            row(
                "zero.z",
                "sheet-zero-z",
                RowWidget::Buttons(sides.into()),
                z.as_str(),
            ),
        ],
    }
}

/// The work zero of a Sheet in short, `Z0 top`: beside the zero mark in the
/// view, and on the row of the Sheet in the Browser (D19 decision 10).
pub fn zero_mark(r: &ResolvedSetup) -> Option<String> {
    match r.zero {
        ZeroSpec::Sheet { z, .. } if r.kind == fluut_model::project::SetupKind::Sheet => {
            Some(tr(&format!("sheet-mark-{}", z.as_str())))
        }
        _ => None,
    }
}

/// What the view says in place of a sheet that has no size yet; `None` for
/// a finished Sheet and for the other kinds.
pub fn unfinished(r: &ResolvedSetup) -> Option<String> {
    if r.kind != fluut_model::project::SetupKind::Sheet {
        return None;
    }
    let missing = r.sheet.unwrap_or_default().missing();
    let names: Vec<String> = missing.iter().map(|k| tr(&format!("sheet-{k}"))).collect();
    (!names.is_empty()).then(|| tr_args("sheet-unfinished", &[("missing", &names.join(", "))]))
}

/// The edit of a row of this module: `sheet.<size>`, `cut_through`,
/// `zero.place` or `zero.z`. `length` reads the entry as a length in mm.
///
/// # Errors
///
/// A message for display under the row.
pub(super) fn edit(
    r: &ResolvedSetup,
    key: &str,
    text: &str,
    length: &dyn Fn() -> Result<Num, String>,
) -> Result<Edit, String> {
    let mut t = Setup::new(&r.id, "");
    let field = match key {
        "cut_through" => {
            let v = length()?;
            if v.v < 0.0 {
                return Err(tr("setup-entry-not-negative"));
            }
            t.cut_through = Some(v);
            "cut_through"
        }
        "zero.place" | "zero.z" => {
            let (mut at, mut z) = zero_of(r);
            if key == "zero.place" {
                at = (SheetAt::ALL.into_iter())
                    .find(|a| a.as_str() == text)
                    .ok_or(NO_FIELD)?;
            } else {
                z = (SheetZ::ALL.into_iter())
                    .find(|z| z.as_str() == text)
                    .ok_or(NO_FIELD)?;
            }
            t.zero = Some(ZeroSpec::Sheet { at, z });
            "zero"
        }
        _ => {
            let mut size = r.sheet.unwrap_or_default();
            let one = key
                .strip_prefix("sheet.")
                .and_then(|k| size.size_mut(k))
                .ok_or(NO_FIELD)?;
            let v = length()?;
            if v.v <= 0.0 {
                return Err(tr("setup-entry-positive"));
            }
            *one = Some(v);
            t.sheet = Some(size);
            "sheet"
        }
    };
    let text = setup_field_text(&t, field);
    Ok(Edit::set_setup_field(&r.id, field, text.as_deref()))
}
