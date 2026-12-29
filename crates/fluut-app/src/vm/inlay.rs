// SPDX-License-Identifier: MIT OR Apache-2.0

//! V inlays in the window (D19 §3.9, #147): what one can be made of, and its
//! values in the inspector.

use crate::change::Change;
use crate::jobs::Edit;
use crate::session::Snapshot;
use crate::text::{data, tr, tr_args};
use crate::vm::Selection;
use crate::vm::artwork::drag::{Drag, dragged};
use crate::vm::artwork::edit::{num, size_of};
use crate::vm::entry::{EntryUnit, evaluate};
use fluut_core::inlay::has_shape;
use fluut_core::ops::{PlugSheet, usual_v_tool};
use fluut_geom::Affine;
use fluut_model::edit::{
    Edit as ModelEdit, InlayEdit, half_field_text, inlay_field_text, placed_field_text,
};
use fluut_model::params::{Num, PValue};
use fluut_model::project::{DisplayUnit, Half, Inlay, Placed, SetupKind, half_id};
use fluut_model::{FieldKind, setup::resolve_setup};

/// What **V inlay** makes of the selection on a Sheet, or why it cannot.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MakeVm {
    pub sheet: String,
    pub artworks: Vec<String>,
    /// Of the artworks.
    pub names: String,
    /// What is missing, a sentence each.
    pub problems: Vec<String>,
    /// The other Sheets for the plugs, `(id, name)`.
    pub others: Vec<(String, String)>,
    /// What a new Sheet for the plugs is called.
    pub new_sheet: String,
}

impl MakeVm {
    pub fn new(s: &Snapshot, selection: &Selection, sheet: &str) -> MakeVm {
        let mut out = MakeVm {
            sheet: sheet.to_owned(),
            ..MakeVm::default()
        };
        let p = &s.project;
        let name = |id: &str| p.setup(id).map_or_else(String::new, |x| data(&x.name));
        out.new_sheet = tr_args("inlay-new-sheet-name", &[("name", &name(sheet))]);
        out.others = (p.setups.iter())
            .filter(|x| x.id != sheet && kind(s, &x.id) == Some(SetupKind::Sheet))
            .map(|x| (x.id.clone(), data(&x.name)))
            .collect();
        if let Selection::Artwork(a) = selection
            && a.sheet.as_deref() == Some(sheet)
        {
            out.artworks = a.artworks().into_iter().map(str::to_owned).collect();
        }
        let names: Vec<String> = (out.artworks.iter())
            .map(|id| super::artwork::name_of(p, id))
            .collect();
        out.names = names.join(", ");
        if out.artworks.is_empty() {
            out.problems.push(tr("inlay-make-no-artwork"));
        }
        for (id, name) in out.artworks.iter().zip(&names) {
            let mut lying = s.lying.get(sheet).into_iter().flatten();
            if !lying.any(|l| l.artwork == *id && has_shape(l)) {
                let text = tr_args("inlay-make-open", &[("name", name)]);
                out.problems.push(text);
            }
        }
        if usual_v_tool(&s.tools).is_none() {
            out.problems.push(tr("inlay-make-no-tool"));
        }
        out
    }

    /// Where the plugs go when there is no question about it.
    pub fn only_sheet(&self) -> Option<PlugSheet> {
        match &self.others[..] {
            [(id, _)] if self.problems.is_empty() => Some(PlugSheet::On(id.clone())),
            _ => None,
        }
    }
}

fn kind(s: &Snapshot, setup: &str) -> Option<SetupKind> {
    resolve_setup(&s.project, setup).ok().map(|r| r.kind)
}

/// The kind of number of row `key`; `None` for what is no number.
fn number_of(key: &str) -> Option<FieldKind> {
    Some(match key {
        "spindle_rpm" => FieldKind::Speed,
        "feed" => FieldKind::Feed,
        "plug.turn" => FieldKind::Angle,
        "step_down" | "stepover" | "pocket_depth" | "glue_gap" | "surface_gap" | "border"
        | "plug.at.0" | "plug.at.1" => FieldKind::Length,
        _ => return None,
    })
}

/// The edit that gives row `key` of `inlay` the value `text`; `None` when it
/// has it. An empty number is the default again.
///
/// # Errors
///
/// A message for display under the row.
pub fn edit(
    s: &Snapshot,
    inlay: &str,
    key: &str,
    text: &str,
    units: DisplayUnit,
) -> Result<Option<ModelEdit>, String> {
    let i = s.project.inlay(inlay);
    let i = i.ok_or_else(|| tr("change-inlay-gone"))?;
    let text = text.trim();
    let value: Option<Num> = match number_of(key).filter(|_| !text.is_empty()) {
        Some(kind) => {
            let v = evaluate(text, EntryUnit::of(kind, units), s.tools.get(&i.tool));
            let v = v.map_err(|e| {
                let text = format!("{text} ({e})");
                tr_args("inspector-invalid-entry", &[("text", &text)])
            })?;
            Some(num(v))
        }
        None => None,
    };
    let quoted = |t: &str| (!t.is_empty()).then(|| PValue::Enum(t.to_owned()).to_toml());
    let half = key
        .split_once('.')
        .and_then(|(h, k)| Some((Half::parse(h)?, k)));
    let e = match half {
        Some((h, k)) if k.starts_with("at.") => {
            let mut at = i.half(h).at;
            at[usize::from(k == "at.1")] = value.unwrap_or(Num::int(0));
            let mut new = i.clone();
            new.half_mut(h).at = at;
            half_edit(i, &new, h, "at")
        }
        Some((h, k)) => {
            let text = match k {
                "setup" | "anchor" => quoted(text),
                "enabled" => (text != "true").then(|| "false".to_owned()),
                _ => value.map(Num::to_toml),
            };
            Some(InlayEdit::set_half(inlay, h, k, text.as_deref()))
        }
        None => {
            let text = match key {
                "artwork" | "tool" => quoted(text),
                _ => value.map(Num::to_toml),
            };
            Some(InlayEdit::set(inlay, key, text.as_deref()))
        }
    };
    let Some(e) = e else {
        return Ok(None);
    };
    let e = ModelEdit::Inlay(e);
    let (new, _) = fluut_model::edit::apply(&s.project, &e).map_err(|e| e.0)?;
    let now = new.inlay(inlay);
    let same = |k| now.map(|x| inlay_field_text(x, k)) == Some(inlay_field_text(i, k));
    // Setting what it is already would be an empty step to undo.
    let still = half.is_none() && same(key) || now == Some(i);
    Ok((!still).then_some(e))
}

/// The edit for field `key` of the half `h`, where `new` differs from `was`.
fn half_edit(was: &Inlay, new: &Inlay, h: Half, key: &str) -> Option<InlayEdit> {
    let text = half_field_text(new, h, key);
    (text != half_field_text(was, h, key))
        .then(|| InlayEdit::set_half(&was.id, h, key, text.as_deref()))
}

/// [`edit`] for the worker, after a look at what the window shows.
///
/// # Errors
///
/// As [`edit`].
pub fn entry(s: &Snapshot, inlay: &str, key: &str, text: &str) -> Result<Option<Edit>, String> {
    let units = s.project.units;
    Ok(edit(s, inlay, key, text, units)?.map(|_| {
        Edit::Change(Change::Inlay {
            inlay: inlay.to_owned(),
            key: key.to_owned(),
            text: text.to_owned(),
            units,
        })
    }))
}

/// Where the plug of `i` lies, as artwork on its Sheet; its size is that of
/// the pocket.
pub fn plug_place(i: &Inlay) -> Placed {
    Placed {
        anchor: i.plug.anchor,
        at: i.plug.at,
        turn: i.plug.turn,
        ..Placed::new(&half_id(&i.id, Half::Plug))
    }
}

/// The edit that moves or turns the plug of `inlay`, whose places count from
/// the front left corner of the Sheet: one undo step.
///
/// # Errors
///
/// The inlay is not there any more.
pub fn drag_edit(s: &Snapshot, inlay: &str, drag: &Drag) -> Result<Option<ModelEdit>, String> {
    let i = s.project.inlay(inlay);
    let i = i.ok_or_else(|| tr("change-inlay-gone"))?;
    let was = plug_place(i);
    let Some(sheet) = &i.plug.setup else {
        return Ok(None);
    };
    let mut lying = s.lying.get(sheet).into_iter().flatten();
    let own = lying.find(|l| l.artwork == was.artwork);
    let (Some(l), Some(size), false) = (own, size_of(s, sheet), matches!(drag, Drag::Size { .. }))
    else {
        return Ok(None);
    };
    let x = dragged(&was, (l, &Affine::identity()), drag, size)?;
    Ok(place_edit(i, &x, "Move the plug of"))
}

/// [`drag_edit`] for the worker, after a look at what the window shows.
///
/// # Errors
///
/// As [`drag_edit`].
pub fn move_plug(s: &Snapshot, inlay: &str, drag: Drag) -> Result<Option<Edit>, String> {
    Ok(drag_edit(s, inlay, &drag)?.map(|_| {
        let inlay = inlay.to_owned();
        Edit::Change(Change::Plug { inlay, drag })
    }))
}

/// The edit that puts the plug of `i` where `x` is.
fn place_edit(i: &Inlay, x: &Placed, label: &str) -> Option<ModelEdit> {
    let was = plug_place(i);
    let edits: Vec<ModelEdit> = ["anchor", "at", "turn"]
        .into_iter()
        .filter(|k| placed_field_text(x, k) != placed_field_text(&was, k))
        .map(|k| {
            let text = placed_field_text(x, k);
            ModelEdit::Inlay(InlayEdit::set_half(&i.id, Half::Plug, k, text.as_deref()))
        })
        .collect();
    (!edits.is_empty()).then(|| ModelEdit::Group {
        label: format!("{label} {}", i.id),
        edits,
    })
}
