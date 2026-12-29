// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools of a toolpath that can have several (#144, D19 §4.2): what a
//! user can do to the list, and the list as the inspector shows it.
//!
//! A toolpath has a tool of its own or a list. The step from the one to the
//! other takes along what is typed for the tool, so that it never has both.
//!
//! A V-carving has its V tool and a list beside it, of the tools that clear
//! its flat areas first (#146). There the list comes and goes alone.

use crate::session::Snapshot;
use crate::text::{field_label, tr};
use crate::vm::inspector::number_value;
use fluut_core::inlay::as_vcarving;
use fluut_model::edit::{Edit as ModelEdit, InlayEdit};
use fluut_model::params::ParamMap;
use fluut_model::project::{FLAT_TOOLS, Project, TOOL_LIST, Toolpath, tool_list_field};
use fluut_model::tools::ToolStore;
use fluut_model::{FieldMeta, PValue, Params, ToolpathTypeId};
use std::borrow::Cow;

/// What a user does to the tools of a toolpath. A place counts from 0.
#[derive(Clone, PartialEq, Debug)]
pub enum ToolAct {
    /// One more tool at the end. The one tool of a toolpath without a list
    /// becomes the first of it.
    Add,
    /// Back to one tool: the first of the list, or the V tool of a V-carving.
    One,
    Use {
        at: usize,
        reference: String,
    },
    /// A value in place of the tool's preset, or the preset again.
    Value {
        at: usize,
        key: &'static str,
        value: Option<PValue>,
    },
    Move {
        at: usize,
        up: bool,
    },
    /// Of two tools the one that stays is the tool of the toolpath. A
    /// V-carving can lose all the tools of its list.
    Remove {
        at: usize,
    },
}

/// The toolpath `id`; the inlay `id` as the V-carving that its values are of
/// ([`as_vcarving`]).
pub fn owner<'a>(p: &'a Project, id: &str) -> Option<Cow<'a, Toolpath>> {
    match p.inlay(id) {
        Some(i) => Some(Cow::Owned(as_vcarving(i))),
        None => p.toolpath(id).map(|(_, t)| Cow::Borrowed(t)),
    }
}

/// The edit that does `act` to toolpath or inlay `id` as it is in `now`; `None` when
/// there is nothing to do. `seen` is the list the window showed.
///
/// # Errors
///
/// The tool is not in the list any more.
pub fn act_edit(
    now: &Snapshot,
    id: &str,
    act: &ToolAct,
    seen: &[ParamMap],
) -> Result<Option<ModelEdit>, String> {
    let gone = || tr("change-tools-moved");
    let tp = owner(&now.project, id).ok_or_else(gone)?;
    let tp = &*tp;
    let Some((field, m)) = list_meta(tp.kind()) else {
        return Ok(None);
    };
    let beside = field == FLAT_TOOLS;
    let list = tp.tool_list();
    let place = |at: usize| place(list.unwrap_or_default(), seen, at, act).ok_or_else(gone);
    let mut new: Vec<ParamMap> = list.unwrap_or_default().to_vec();
    let label = match act {
        ToolAct::Add => {
            if list.is_none() && !beside {
                if tp.tool.is_empty() {
                    return Ok(None);
                }
                new.push(own_entry(tp, m)?);
            }
            let tool = match new.last() {
                Some(e) => next_tool(&now.tools, tool_of(e)),
                None => fluut_core::ops::default_tool(ToolpathTypeId::Pocket2d).to_owned(),
            };
            new.push(entry(m, &tool)?);
            "Add tool to"
        }
        ToolAct::One => {
            if list.is_none() || new.is_empty() {
                return Ok(None);
            }
            new.truncate(usize::from(!beside));
            "Use one tool in"
        }
        ToolAct::Use { at, reference } => {
            let at = place(*at)?;
            let v = Some(PValue::Enum(reference.clone()));
            new[at] = new[at].clone().with(m.item_fields(), "tool", v)?;
            "Change tool of"
        }
        ToolAct::Value { at, key, value } => {
            let at = place(*at)?;
            let e = new[at].clone();
            new[at] = e.with(m.item_fields(), key, value.clone())?;
            "Change tool value of"
        }
        ToolAct::Move { at, up } => {
            let at = place(*at)?;
            let to = if *up { at.checked_sub(1) } else { Some(at + 1) };
            let Some(to) = to.filter(|x| *x < new.len()) else {
                return Ok(None);
            };
            new.swap(at, to);
            "Move tool of"
        }
        ToolAct::Remove { at } => {
            // The only one stays: a toolpath has a tool.
            if new.len() < 2 && !beside {
                return Ok(None);
            }
            new.remove(place(*at)?);
            "Remove tool of"
        }
    };
    let single = matches!(act, ToolAct::One | ToolAct::Remove { .. }) && new.len() == 1;
    let edits = if beside {
        let v = (!new.is_empty()).then_some(PValue::Tables(new));
        let text = v.as_ref().map(PValue::to_toml);
        if now.project.inlay(id).is_some() {
            let e = InlayEdit::set(id, "clear_tools", text.as_deref());
            vec![ModelEdit::Inlay(e)]
        } else {
            vec![set(id, field, v.as_ref())]
        }
    } else if single {
        to_one(id, &new[0])
    } else if list == Some(&new[..]) {
        return Ok(None);
    } else {
        to_list(tp, list.is_none(), new)
    };
    // A group is a step to undo of its own, also after one like it.
    Ok(Some(ModelEdit::Group {
        label: format!("{label} {id}"),
        edits,
    }))
}

/// What typing `text` does in the box of value `key` of tool `at`: empty takes the
/// preset again.
///
/// # Errors
///
/// A message for display under the box.
pub fn typed(s: &Snapshot, id: &str, at: usize, key: &str, text: &str) -> Result<ToolAct, String> {
    let gone = || tr("change-tools-moved");
    let tp = owner(&s.project, id).ok_or_else(gone)?;
    let e = tp.tool_list().and_then(|l| l.get(at)).ok_or_else(gone)?;
    let fields = list_meta(tp.kind()).map_or(&[][..], |(_, m)| m.item_fields());
    let m = fields.iter().find(|m| m.key == key).ok_or_else(gone)?;
    Ok(ToolAct::Value {
        at,
        key: m.key,
        value: number_value(s, m, tool_of(e), text)?,
    })
}

/// The field with the list of tools of a type that has one.
pub fn list_meta(kind: ToolpathTypeId) -> Option<(&'static str, &'static FieldMeta)> {
    let field = tool_list_field(kind)?;
    Params::meta(kind, field).map(|m| (field, m))
}

/// The entry in `list` that stood at `at` in `seen`.
fn place(list: &[ParamMap], seen: &[ParamMap], at: usize, act: &ToolAct) -> Option<usize> {
    let want = seen.get(at)?;
    if list.get(at) == Some(want) {
        return Some(at);
    }
    if let Some(i) = list.iter().position(|e| e == want) {
        return Some(i);
    }
    // Its values changed since. Only the very one is removed.
    let tools = |l: &[ParamMap]| l.iter().map(|e| tool_of(e).to_owned()).collect::<Vec<_>>();
    let same = tools(list) == tools(seen) && !matches!(act, ToolAct::Remove { .. });
    same.then_some(at)
}

/// What an entry has, and where a toolpath with one tool has it.
pub const VALUES: [(&str, &str); 4] = [
    ("spindle_rpm", "tool_params.spindle_rpm"),
    ("feed", "tool_params.feed.cut"),
    ("step_down", "passes.step_down"),
    ("stepover", "passes.stepover"),
];

/// The reference of the tool of an entry.
pub fn tool_of(entry: &ParamMap) -> &str {
    match entry.get("tool") {
        Some(PValue::Enum(s)) => s,
        _ => "",
    }
}

fn entry(m: &FieldMeta, reference: &str) -> Result<ParamMap, String> {
    let v = Some(PValue::Enum(reference.to_owned()));
    ParamMap::default().with(m.item_fields(), "tool", v)
}

/// The tool of `tp` and what is typed for it, as an entry.
fn own_entry(tp: &Toolpath, m: &FieldMeta) -> Result<ParamMap, String> {
    let mut e = entry(m, &tp.tool)?;
    for (key, path) in VALUES {
        if let Some(v) = tp.params.get(path) {
            e = e.with(m.item_fields(), key, Some(v.clone()))?;
        }
    }
    Ok(e)
}

fn set(id: &str, key: &str, v: Option<&PValue>) -> ModelEdit {
    ModelEdit::set_toolpath_field(id, key, v.map(PValue::to_toml).as_deref())
}

/// The toolpath with this list. When it had one tool, all that is typed for
/// one tool goes.
fn to_list(tp: &Toolpath, had_one: bool, list: Vec<ParamMap>) -> Vec<ModelEdit> {
    let mut edits = Vec::new();
    if had_one {
        edits.push(set(&tp.id, "tool", None));
        let typed = of_one_tool(tp);
        edits.extend(typed.iter().map(|path| set(&tp.id, path, None)));
    }
    edits.push(set(&tp.id, TOOL_LIST, Some(&PValue::Tables(list))));
    edits
}

/// The toolpath with the tool of `e` alone.
fn to_one(id: &str, e: &ParamMap) -> Vec<ModelEdit> {
    let tool = e.get("tool");
    let mut edits = vec![set(id, TOOL_LIST, None), set(id, "tool", tool)];
    edits.extend(VALUES.map(|(key, path)| set(id, path, e.get(key))));
    edits
}

/// Whether field `path` is for one tool, and so has no place beside a list
/// that stands in the place of the tool.
pub fn is_of_one_tool(path: &str) -> bool {
    path.starts_with("tool_params.feed.") || VALUES.iter().any(|(_, own)| *own == path)
}

/// The fields with a value typed that are for one tool.
fn of_one_tool(tp: &Toolpath) -> Vec<String> {
    (Params::leaf_fields(tp.kind()).into_iter())
        .map(|(path, _)| path)
        .filter(|path| is_of_one_tool(path) && tp.params.get(path).is_some())
        .collect()
}

/// The typed feeds that an entry of a list has no place for, by their names:
/// with a list they come from the presets.
pub fn lost_feeds(tp: &Toolpath) -> Vec<String> {
    if tool_list_field(tp.kind()) != Some(TOOL_LIST) {
        return Vec::new();
    }
    (of_one_tool(tp).iter())
        .filter(|path| !VALUES.iter().any(|(_, own)| own == path))
        .filter_map(|path| Params::meta(tp.kind(), path))
        .map(field_label)
        .collect()
}

/// The tool to propose after `last`: the next smaller one of the same shape,
/// from the same library if it has one, or `last` again.
fn next_tool(tools: &ToolStore, last: &str) -> String {
    let Some(before) = tools.get(last) else {
        return last.to_owned();
    };
    let library = last.split_once('#').map_or("", |(l, _)| l);
    let mut best: Option<(bool, f64, String)> = None;
    for l in tools.libraries() {
        for t in &l.tools {
            if t.shape != before.shape || t.diameter >= before.diameter || t.diameter <= 0.0 {
                continue;
            }
            let own = l.id == library;
            let better = |(o, d, _): &(bool, f64, String)| (own, t.diameter) > (*o, *d);
            if best.as_ref().is_none_or(better) {
                best = Some((own, t.diameter, format!("{}#{}", l.id, t.id)));
            }
        }
    }
    best.map_or_else(|| last.to_owned(), |(_, _, r)| r)
}
