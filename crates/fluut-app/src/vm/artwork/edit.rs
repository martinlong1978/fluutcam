// SPDX-License-Identifier: MIT OR Apache-2.0

//! The edits of artwork on a Sheet. Each keeps a part of what is there, so
//! the worker makes them from the project as it is by then (#131).

use super::drag::{Drag, dragged};
use crate::change::Change;
use crate::jobs::Edit;
use crate::session::Snapshot;
use crate::text::{tr, tr_args};
use crate::vm::entry::{EntryUnit, evaluate};
use fluut_geom::Affine;
use fluut_model::FieldKind;
use fluut_model::edit::{ArtworkEdit, Edit as ModelEdit, placed_field_text};
use fluut_model::params::Num;
use fluut_model::project::{DisplayUnit, Placed, SheetAt};
use fluut_model::setup::resolve_setup;
use std::collections::BTreeMap;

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
    /// To the middle of the sheet. Several go there together, and keep their
    /// places to each other.
    Centre,
    /// A quarter turn counter-clockwise, about its anchor.
    Turn,
    /// Left and right exchanged, as it is seen on the sheet.
    Mirror,
    Hide(bool),
    /// Moved, turned or sized with the pointer. Its places count from the
    /// front left corner of the sheet.
    Drag(Drag),
}

/// Width and height of artwork `x` before it is turned, mm; `None` when it has
/// no curve or its file is not loaded.
pub fn size(s: &Snapshot, x: &Placed) -> Option<[f64; 2]> {
    let [w, h] = s.artwork.get(&x.artwork)?.size?;
    Some([w * x.scale[0].v, h * x.scale[1].v])
}

/// A whole number is written as one.
pub(in crate::vm) fn num(v: f64) -> Num {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        Num::int(v as i64)
    } else {
        Num::float(v)
    }
}

/// `x` turned to `degrees`, in 0 to 360.
pub(super) fn turn_to(x: &mut Placed, degrees: f64) {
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

/// Width and length of the sheet `id`, mm.
pub(in crate::vm) fn size_of(s: &Snapshot, id: &str) -> Option<[f64; 2]> {
    let size = resolve_setup(&s.project, id).ok()?.sheet?.mm()?;
    Some([size[0], size[1]])
}

/// The places `at` that bring the box round all of `on` to the middle of the
/// sheet, for each that has a curve and whose file is loaded. The others stay
/// where they are.
fn centred(s: &Snapshot, sheet: &str, on: &[&Placed]) -> BTreeMap<String, [Num; 2]> {
    let Some([w, l]) = size_of(s, sheet) else {
        return BTreeMap::new();
    };
    let lying = s.lying.get(sheet).into_iter().flatten();
    let boxes: BTreeMap<&str, [f64; 4]> = lying
        .filter_map(|l| Some((l.artwork.as_str(), l.bounds?)))
        .collect();
    let there = |x: &&&Placed| boxes.contains_key(x.artwork.as_str());
    let all = (on.iter().filter(there))
        .map(|x| boxes[x.artwork.as_str()])
        .reduce(|a, b| {
            [
                a[0].min(b[0]),
                a[1].min(b[1]),
                a[2].max(b[2]),
                a[3].max(b[3]),
            ]
        });
    let Some(all) = all else {
        return BTreeMap::new();
    };
    // To a nanometre, so that what is in the middle does not move by the last
    // bits of a sum.
    let near = |v: f64, parts: f64| (v * parts).round() / parts;
    let by = [w - all[0] - all[2], l - all[1] - all[3]].map(|v| near(v / 2.0, 1e6));
    let to = |at: Num, by: f64| {
        if by == 0.0 {
            at
        } else {
            num(near(at.v + by, 1e9))
        }
    };
    (on.iter().filter(there))
        .map(|x| (x.artwork.clone(), [to(x.at[0], by[0]), to(x.at[1], by[1])]))
        .collect()
}

/// Why several artworks cannot go to the middle of `sheet` together. A single
/// one always can: its anchor goes there, whatever the sizes are.
pub(crate) fn why_not_centre(s: &Snapshot, sheet: &str, ids: &[String]) -> Option<&'static str> {
    if ids.len() < 2 {
        return None;
    }
    if size_of(s, sheet).is_none() {
        return Some("why-sheet-no-size");
    }
    let mut lying = s.lying.get(sheet).into_iter().flatten();
    let sized = lying.any(|l| l.bounds.is_some() && ids.contains(&l.artwork));
    (!sized).then_some("why-artwork-no-size")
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
    let sheet_size = size_of(s, sheet);
    let together = match act {
        Act::Centre if on.len() > 1 => Some(centred(s, sheet, &on)),
        _ => None,
    };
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
            Act::Centre if let Some(to) = &together => {
                if let Some(at) = to.get(&x.artwork) {
                    x.at = *at;
                }
            }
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
            Act::Drag(d) => {
                let all = s.lying.get(sheet).into_iter().flatten();
                let mut own = all.filter(|l| l.artwork == x.artwork);
                // Without a sheet or its file it has no place to go from.
                if let (Some(l), Some(size)) = (own.next(), sheet_size) {
                    x = dragged(&x, (l, &Affine::identity()), d, size)?;
                }
            }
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
        Act::Drag(Drag::Move { .. }) => "Move artwork",
        Act::Drag(Drag::Turn { .. }) => "Turn artwork",
        Act::Drag(Drag::Size { .. }) => "Size artwork",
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
    // A setting of a shape is of the artwork, on a Sheet or not.
    if key.starts_with("shape.") {
        let units = s.project.units;
        let change = super::draw::setting_edit(s, id, key, text, units)?;
        return Ok(change.map(|_| {
            Edit::Change(Change::Shape {
                artwork: id.to_owned(),
                key: key.to_owned(),
                text: text.to_owned(),
                units,
            })
        }));
    }
    let row = Act::Row {
        key: key.to_owned(),
        text: text.to_owned(),
        units: s.project.units,
        keep,
    };
    act(s, sheet, &[id], row)
}
