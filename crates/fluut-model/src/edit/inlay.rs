// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of inlays (D19 §3.9), and of the order of the rows of a Setup.

use super::{Changed, EditError, R, e, fragment, insert, setup_at, value};
use crate::project::{
    Cx, HALF_KEYS, Half, INLAY_KEYS, Inlay, LoadError, Project, half_id, half_of, half_value,
    inlay_value, row_ids, set_rows, write_inlay,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// One change to an inlay. Values are in file syntax, as in [`super::Edit`].
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub enum InlayEdit {
    /// An `[[inlay]]` table. A half on a Setup that does not say `after` what
    /// it comes gets the last row.
    Add { at: Option<u32>, text: String },
    /// `value` is an inline TOML value; `None` for what an absent key means.
    Set {
        inlay: String,
        key: String,
        value: Option<String>,
    },
    /// The same for a key of a half: `half` is `pocket` or `plug`. On another
    /// `setup` it gets the last row.
    SetHalf {
        inlay: String,
        half: String,
        key: String,
        value: Option<String>,
    },
    /// Takes both halves off their Sheets, and the inlay out of the project.
    Remove(String),
    /// Moves a row of a Setup, a toolpath or a half ([`half_id`]), to another
    /// position among all of its rows.
    MoveRow { setup: String, row: String, to: u32 },
}

impl InlayEdit {
    pub fn add(at: Option<usize>, i: &Inlay) -> InlayEdit {
        let mut text = String::new();
        write_inlay(&mut text, i);
        InlayEdit::Add {
            at: at.map(|a| a as u32),
            text,
        }
    }

    pub fn set(inlay: &str, key: &str, value: Option<&str>) -> InlayEdit {
        InlayEdit::Set {
            inlay: inlay.to_owned(),
            key: key.to_owned(),
            value: value.map(str::to_owned),
        }
    }

    pub fn set_half(inlay: &str, half: Half, key: &str, value: Option<&str>) -> InlayEdit {
        InlayEdit::SetHalf {
            inlay: inlay.to_owned(),
            half: half.as_str().to_owned(),
            key: key.to_owned(),
            value: value.map(str::to_owned),
        }
    }

    pub(super) fn label(&self) -> String {
        match self {
            InlayEdit::Add { .. } => "Add inlay".into(),
            InlayEdit::Set { inlay, key, .. } => format!("Set {key} of {inlay}"),
            InlayEdit::SetHalf {
                inlay, half, key, ..
            } => format!("Set {key} of the {half} of {inlay}"),
            InlayEdit::Remove(id) => format!("Remove {id}"),
            InlayEdit::MoveRow { row, .. } => match half_of(row) {
                Some((i, h)) => format!("Move the {} of {i}", h.as_str()),
                None => format!("Move {row}"),
            },
        }
    }

    /// `(target, key)`, as [`super::Edit::coalesce_key`].
    pub(super) fn coalesce_key(&self) -> Option<(String, &str)> {
        match self {
            InlayEdit::Set { inlay, key, .. } => Some((inlay.clone(), key)),
            InlayEdit::SetHalf {
                inlay, half, key, ..
            } => Some((format!("{inlay}/{half}"), key)),
            _ => None,
        }
    }
}

fn wrong(x: LoadError) -> EditError {
    EditError(x.0)
}

fn known(p: &Project, inlay: &str) -> R<usize> {
    p.inlays
        .iter()
        .position(|i| i.id == inlay)
        .ok_or_else(|| EditError(format!("inlay `{inlay}` is not in the project")))
}

/// The rows of Setup `setup`, when a half is among them: only then has an
/// edit of its toolpaths to keep their order.
pub(super) fn rows_with_halves(p: &Project, setup: &str) -> Option<Vec<String>> {
    let rows = row_ids(p, setup);
    rows.iter().any(|r| half_of(r).is_some()).then_some(rows)
}

/// The rows of Setup `setup` without `row`, for the halves that stay.
pub(super) fn without(p: &mut Project, rows: Option<Vec<String>>, row: &str) {
    if let Some(mut rows) = rows {
        rows.retain(|r| r != row);
        set_rows(p, &rows);
    }
}

/// Takes the halves off Setup `id`, which is gone.
pub(super) fn off_setup(p: &mut Project, id: &str, ch: &mut Changed) {
    for i in &mut p.inlays {
        for half in Half::ALL {
            let h = i.half_mut(half);
            if h.setup.as_deref() == Some(id) {
                h.setup = None;
                h.after = None;
                ch.insert(i.id.clone());
            }
        }
    }
}

/// Takes a half off its Setup.
fn take_off(p: &mut Project, k: usize, half: Half) {
    let row = half_id(&p.inlays[k].id, half);
    if let Some(s) = p.inlays[k].half(half).setup.clone() {
        let rows = row_ids(p, &s);
        without(p, Some(rows), &row);
    }
    let h = p.inlays[k].half_mut(half);
    h.setup = None;
    h.after = None;
}

/// Puts a half on `setup`, in the last row.
fn put_last(p: &mut Project, k: usize, half: Half, setup: String) {
    let last = row_ids(p, &setup).pop();
    let h = p.inlays[k].half_mut(half);
    h.setup = Some(setup);
    h.after = last;
}

pub(super) fn apply(p: &mut Project, edit: &InlayEdit, ch: &mut Changed) -> R<()> {
    match edit {
        InlayEdit::Add { at, text } => {
            let mut i = inlay_from_text(text)?;
            let id = i.id.clone();
            ch.insert(id.clone());
            // Both come in one after the other.
            let on = Half::ALL.map(|h| {
                let new = i.half(h).after.is_none();
                i.half(h).setup.clone().filter(|_| new)
            });
            for (h, _) in Half::ALL.into_iter().zip(&on).filter(|x| x.1.is_some()) {
                i.half_mut(h).setup = None;
            }
            insert(&mut p.inlays, *at, i)?;
            let k = known(p, &id)?;
            for (h, setup) in Half::ALL.into_iter().zip(on) {
                if let Some(s) = setup {
                    setup_at(p, &s)?;
                    put_last(p, k, h, s);
                }
            }
        }
        InlayEdit::Set {
            inlay,
            key,
            value: v,
        } => {
            if !INLAY_KEYS.contains(&key.as_str()) {
                return e(format!("`{key}` of an inlay cannot be changed"));
            }
            let k = known(p, inlay)?;
            let v = v.as_deref().map(value).transpose()?;
            Cx::new(&mut Vec::new())
                .inlay_key(&mut p.inlays[k], key, v.as_ref())
                .map_err(wrong)?;
            ch.insert(inlay.clone());
        }
        InlayEdit::SetHalf {
            inlay,
            half,
            key,
            value: v,
        } => {
            let Some(half) = Half::parse(half) else {
                return e(format!(
                    "`{half}` is not a half of an inlay: pocket or plug"
                ));
            };
            if !HALF_KEYS.contains(&key.as_str()) || key == "after" {
                return e(format!("`{key}` of a half cannot be changed"));
            }
            let k = known(p, inlay)?;
            let v = v.as_deref().map(value).transpose()?;
            let mut new = p.inlays[k].clone();
            Cx::new(&mut Vec::new())
                .half_key(&mut new, half, key, v.as_ref())
                .map_err(wrong)?;
            if key == "setup" {
                let to = new.half(half).setup.clone();
                if to != p.inlays[k].half(half).setup {
                    take_off(p, k, half);
                    if let Some(s) = to {
                        setup_at(p, &s)?;
                        put_last(p, k, half, s);
                    }
                }
            } else {
                p.inlays[k] = new;
            }
            ch.insert(inlay.clone());
        }
        InlayEdit::Remove(id) => {
            let k = known(p, id)?;
            for h in Half::ALL {
                take_off(p, k, h);
            }
            p.inlays.remove(k);
            ch.insert(id.clone());
        }
        InlayEdit::MoveRow { setup, row, to } => {
            let si = setup_at(p, setup)?;
            let mut rows = row_ids(p, setup);
            let Some(k) = rows.iter().position(|r| r == row) else {
                return e(format!("`{row}` is not a row of Setup `{setup}`"));
            };
            let x = rows.remove(k);
            insert(&mut rows, Some(*to), x)?;
            set_rows(p, &rows);
            // The toolpaths have the order of the list that they are in.
            let place = |id: &str| rows.iter().position(|r| r == id);
            let all = &p.setups[si].toolpaths;
            if !all.iter().map(|t| place(&t.id)).is_sorted() {
                Arc::make_mut(&mut p.setups[si])
                    .toolpaths
                    .sort_by_key(|t| place(&t.id));
            }
            ch.insert(half_of(row).map_or(row.as_str(), |x| x.0).to_owned());
        }
    }
    Ok(())
}

/// The inlay of a text with one `[[inlay]]` table.
pub fn inlay_from_text(text: &str) -> R<Inlay> {
    let mut f = fragment(text)?;
    let others = f.setups.len() + f.geometry.len() + f.artwork.len();
    if f.inlays.len() != 1 || others > 0 {
        return e("expected one [[inlay]] table");
    }
    Ok(f.inlays.remove(0))
}

/// The inline value of `key` of an inlay as it is now; `None` for an absent
/// one.
pub fn inlay_field_text(i: &Inlay, key: &str) -> Option<String> {
    inlay_value(i, key)
}

/// The same for a key of a half.
pub fn half_field_text(i: &Inlay, half: Half, key: &str) -> Option<String> {
    half_value(i, half, key)
}
