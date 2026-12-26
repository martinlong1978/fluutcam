// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of artwork on a Sheet. Each keeps a part of what is there, so
//! the worker makes them from the project as it is by then (#131).

use crate::change::Change;
use crate::jobs::Edit;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::entry::{EntryUnit, evaluate};
use fluut_model::FieldKind;
use fluut_model::edit::{ArtworkEdit, Edit as ModelEdit, placed_field_text};
use fluut_model::params::Num;
use fluut_model::project::{DisplayUnit, Placed, SheetAt};

/// What is done to artwork on a Sheet.
#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    /// A value of a row of the inspector. `keep`: width and height keep their
    /// proportions.
    Row {
        key: String,
        text: String,
        units: DisplayUnit,
        keep: bool,
    },
    /// To the middle of the sheet.
    Centre,
    /// A quarter turn counter-clockwise, about its anchor.
    Turn,
    /// Left and right exchanged, as it is seen on the sheet.
    Mirror,
    Hide(bool),
}

/// Width and height of artwork `x` before it is turned, mm; `None` when it has
/// no curve or its file is not loaded.
pub fn size(s: &Snapshot, x: &Placed) -> Option<[f64; 2]> {
    let [w, h] = s.artwork.get(&x.artwork)?.size?;
    Some([w * x.scale[0].v, h * x.scale[1].v])
}

/// A whole number is written as one.
fn num(v: f64) -> Num {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Num::int(v as i64)
    } else {
        Num::float(v)
    }
}

/// `x` turned to `degrees`, in 0 to 360.
fn turn_to(x: &mut Placed, degrees: f64) {
    x.turn = num(degrees.rem_euclid(360.0));
}

/// Left and right exchanged as it lies. The file mirrors the artwork before it
/// turns it, so a turned one turns the other way then.
fn mirror(x: &mut Placed) {
    x.mirror = !x.mirror;
    if x.turn.v != 0.0 {
        turn_to(x, -x.turn.v);
    }
}

/// `x` with the value `text` in row `key`.
fn set(
    s: &Snapshot,
    x: &mut Placed,
    (key, text): (&str, &str),
    units: DisplayUnit,
    keep: bool,
) -> Result<(), String> {
    let text = text.trim();
    let eval = |kind: FieldKind| {
        evaluate(text, EntryUnit::of(kind, units), None).map_err(|e| {
            let text = format!("{text} ({e})");
            tr_args("inspector-invalid-entry", &[("text", &text)])
        })
    };
    match key {
        "anchor" => {
            x.anchor = (SheetAt::ALL.into_iter())
                .find(|a| a.as_str() == text)
                .ok_or("no such place")?;
        }
        "at.0" => x.at[0] = num(eval(FieldKind::Length)?),
        "at.1" => x.at[1] = num(eval(FieldKind::Length)?),
        "turn" => x.turn = num(eval(FieldKind::Angle)?),
        "mirror" => {
            if (text == "true") != x.mirror {
                mirror(x);
            }
        }
        "size.0" | "size.1" => {
            let i = usize::from(key == "size.1");
            let v = eval(FieldKind::Length)?;
            if v <= 0.0 {
                return Err(tr("setup-entry-positive"));
            }
            let drawn = s.artwork.get(&x.artwork).and_then(|a| a.size);
            // A straight line has no height that a factor could change.
            let own = drawn.map(|d| d[i]).filter(|d| *d > 1e-9);
            let own = own.ok_or_else(|| tr("artwork-no-size"))?;
            let (new, old) = (v / own, x.scale[i].v);
            let other = &mut x.scale[1 - i];
            if keep {
                // Equal factors stay equal to the last bit: two that differ
                // would bend the arcs.
                *other = num(if other.v == old {
                    new
                } else {
                    other.v * (new / old)
                });
            }
            x.scale[i] = num(new);
        }
        _ => return Err("no such field".to_owned()),
    }
    Ok(())
}

/// The edit that does `act` to the artwork `ids` on the Sheet `sheet`, one
/// undo step. Artwork that is not there any more is left out.
///
/// # Errors
///
/// A message for display under the row, or in the status line.
pub fn act_edit(
    s: &Snapshot,
    sheet: &str,
    ids: &[String],
    act: &Act,
) -> Result<Option<ModelEdit>, String> {
    let setup = s
        .project
        .setup(sheet)
        .ok_or_else(|| tr("change-artwork-gone"))?;
    let on: Vec<&Placed> = ids.iter().filter_map(|id| setup.placed(id)).collect();
    if on.is_empty() {
        return Err(tr("change-artwork-gone"));
    }
    let mut edits = Vec::new();
    for was in on {
        let mut x = was.clone();
        match act {
            Act::Row {
                key,
                text,
                units,
                keep,
            } => set(s, &mut x, (key, text), *units, *keep)?,
            Act::Centre => {
                x.anchor = SheetAt::Centre;
                x.at = [Num::int(0); 2];
            }
            Act::Turn => {
                let now = x.turn.v;
                turn_to(&mut x, now + 90.0);
            }
            Act::Mirror => mirror(&mut x),
            Act::Hide(on) => x.hidden = *on,
        }
        let keys = ["anchor", "at", "turn", "scale", "mirror", "hidden"];
        for key in keys {
            let value = placed_field_text(&x, key);
            if value != placed_field_text(was, key) {
                edits.push(ModelEdit::Artwork(ArtworkEdit::SetPlace {
                    setup: sheet.to_owned(),
                    artwork: x.artwork.clone(),
                    key: key.to_owned(),
                    value,
                }));
            }
        }
    }
    let label = match act {
        Act::Row { .. } => "Place artwork",
        Act::Centre => "Centre on sheet",
        Act::Turn => "Turn artwork",
        Act::Mirror => "Mirror artwork",
        Act::Hide(true) => "Hide artwork",
        Act::Hide(false) => "Show artwork",
    };
    Ok(match (edits.len(), act) {
        (0, _) => None,
        (1, Act::Row { .. }) => edits.pop(),
        _ => Some(ModelEdit::Group {
            label: label.to_owned(),
            edits,
        }),
    })
}

/// [`act_edit`] for the worker, after a look at what the window shows.
///
/// # Errors
///
/// As [`act_edit`].
pub fn act(s: &Snapshot, sheet: &str, ids: &[&str], act: Act) -> Result<Option<Edit>, String> {
    let ids: Vec<String> = ids.iter().map(|x| (*x).to_owned()).collect();
    act_edit(s, sheet, &ids, &act)?;
    Ok(Some(Edit::Change(Change::Artwork {
        sheet: sheet.to_owned(),
        ids,
        act,
    })))
}

/// A new value of row `key` of the inspector.
///
/// # Errors
///
/// A message for display under the row.
pub fn entry(
    s: &Snapshot,
    (sheet, id): (&str, &str),
    key: &str,
    text: &str,
    keep: bool,
) -> Result<Option<Edit>, String> {
    let row = Act::Row {
        key: key.to_owned(),
        text: text.to_owned(),
        units: s.project.units,
        keep,
    };
    act(s, sheet, &[id], row)
}
