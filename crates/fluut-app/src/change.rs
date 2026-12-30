// SPDX-License-Identifier: MIT OR Apache-2.0

//! Changes the window asks for that keep part of what is there: an item of a
//! list, one number of a field, a place among neighbours.
//!
//! The window's snapshot may be behind, since edits are allowed while the
//! worker is busy and are done after that (#131). So the window does not send the new
//! whole value: it sends what the user did, as a [`Change`], and the worker
//! makes the [`Edit`] from the project as it is when it gets there. What the
//! user saw decides what was meant (a click on a picked face removes it, a
//! number is in the unit shown).
//!
//! The functions here make a change from the window's snapshot. They give
//! none, or why, when there is nothing to do there.

use crate::jobs::Edit;
use crate::session::Snapshot;
use crate::text::tr;
use crate::vm::Selection;
use crate::vm::artwork::drag::Drag;
use crate::vm::artwork::draw::{self, Drawn};
use crate::vm::artwork::edit::{Act, act_edit};
use crate::vm::handles::{self, HandleKind};
use crate::vm::inlay;
use crate::vm::tool_libs::{self, AddError};
use crate::vm::tool_list::{self, ToolAct};
use fluut_model::params::ParamMap;
use fluut_model::project::{DisplayUnit, Fixture};
use fluut_model::{PValue, Sel};
use std::borrow::Cow;
use std::path::{Path, PathBuf};

#[derive(Clone, PartialEq, Debug)]
pub enum Change {
    /// Items added to and removed from a toolpath's selection field.
    Select {
        toolpath: String,
        path: String,
        add: Vec<Sel>,
        remove: Vec<Sel>,
    },
    /// A shape drawn on a Sheet.
    Draw {
        sheet: String,
        drawn: Box<Drawn>,
    },
    /// A value of a row of the settings of a shape.
    Shape {
        artwork: String,
        key: String,
        text: String,
        units: DisplayUnit,
    },
    /// A second one of each of the artwork `ids`.
    Duplicate {
        sheet: Option<String>,
        ids: Vec<String>,
    },
    /// A value of row `key` of a Setup.
    Setup {
        setup: String,
        key: String,
        text: String,
        /// The unit a number was typed in.
        units: DisplayUnit,
        /// The fixtures the window showed: a row names one by its place.
        fixtures: Vec<Fixture>,
    },
    /// A new reference or offset of a height; the other stays.
    Height {
        toolpath: String,
        path: String,
        reference: Option<String>,
        offset: Option<String>,
        units: DisplayUnit,
    },
    /// The zero handle dropped on a target.
    Zero {
        setup: String,
        key: String,
    },
    /// A handle dragged to a length.
    Drag {
        setup: String,
        kind: HandleKind,
        mm: f64,
    },
    /// The index dial turned to an angle.
    Angle {
        setup: String,
        deg: f64,
    },
    /// A Setup or toolpath moved past the neighbour it had.
    Step {
        item: Selection,
        up: bool,
        neighbour: String,
    },
    /// A row dropped on another.
    Drop {
        item: Selection,
        on: Selection,
    },
    /// Something done to artwork on a Sheet.
    Artwork {
        sheet: String,
        ids: Vec<String>,
        act: Act,
    },
    /// Something done to the tools of a toolpath (#144).
    Tools {
        toolpath: String,
        act: ToolAct,
        /// The list the window showed: a place in it names one of its tools.
        seen: Vec<ParamMap>,
    },
    /// A value of row `key` of an inlay (#147).
    Inlay {
        inlay: String,
        key: String,
        text: String,
        units: DisplayUnit,
    },
    /// The plug of an inlay moved or turned with the pointer.
    Plug {
        inlay: String,
        drag: Drag,
    },
    AddLibrary(PathBuf),
    /// By its reference, as the project lists it.
    RemoveLibrary(String),
}

impl Change {
    /// The edit this change is in `now`; `None` when it is made already.
    ///
    /// # Errors
    ///
    /// Why it cannot be made any more, to show in the status line.
    pub fn edit(&self, now: &Snapshot) -> Result<Option<Edit>, String> {
        let edit = match self {
            Change::Select {
                toolpath,
                path,
                add,
                remove,
            } => {
                let was = crate::vm::pick::selected(now, toolpath, path);
                let mut items = was.clone();
                items.retain(|x| !remove.contains(x));
                for x in add {
                    if !items.contains(x) {
                        items.push(x.clone());
                    }
                }
                if items == was {
                    return Ok(None);
                }
                let v = (!items.is_empty()).then_some(PValue::Selection(items));
                return Ok(Some(crate::vm::inspector::value_edit(toolpath, path, v)));
            }
            Change::Setup {
                setup,
                key,
                text,
                units,
                fixtures,
            } => {
                let now = in_units(now, *units);
                let key = fixture_row(&now, setup, key, fixtures)?;
                Some(Edit::Model(crate::vm::setup::setup_edit(
                    &now, setup, &key, text,
                )?))
            }
            Change::Height {
                toolpath,
                path,
                reference,
                offset,
                units,
            } => Some(crate::vm::inspector::height_edit(
                &in_units(now, *units),
                toolpath,
                path,
                reference.as_deref(),
                offset.as_deref(),
            )?),
            Change::Zero { setup, key } => handles::zero_edit(now, setup, key),
            Change::Drag { setup, kind, mm } => handles::value_edit(now, setup, *kind, *mm)?,
            Change::Angle { setup, deg } => handles::dial::angle_edit(now, setup, *deg),
            Change::Step {
                item,
                up,
                neighbour,
            } => {
                let moved = (beside(now, item, *up).as_ref() == Some(neighbour))
                    .then(|| crate::vm::tree::step_edit(now, item, *up))
                    .flatten();
                Some(Edit::Model(moved.ok_or_else(|| tr("change-list-moved"))?))
            }
            Change::Drop { item, on } => {
                let e = crate::vm::tree::drop_edit(now, item, on);
                Some(Edit::Model(e.ok_or_else(|| tr("change-list-moved"))?))
            }
            Change::Artwork { sheet, ids, act } => act_edit(now, sheet, ids, act)?.map(Edit::Model),
            Change::Draw { sheet, drawn } => Some(Edit::Model(draw::add_edit(now, sheet, drawn)?)),
            Change::Shape {
                artwork,
                key,
                text,
                units,
            } => draw::setting_edit(now, artwork, key, text, *units)?.map(Edit::Model),
            Change::Duplicate { sheet, ids } => Some(Edit::Model(draw::duplicate_edit(
                now,
                sheet.as_deref(),
                ids,
            )?)),
            Change::Tools {
                toolpath,
                act,
                seen,
            } => tool_list::act_edit(now, toolpath, act, seen)?.map(Edit::Model),
            Change::Inlay {
                inlay,
                key,
                text,
                units,
            } => inlay::edit(now, inlay, key, text, *units)?.map(Edit::Model),
            Change::Plug { inlay, drag } => inlay::drag_edit(now, inlay, drag)?.map(Edit::Model),
            Change::AddLibrary(file) => match tool_libs::add_edit(&now.project, dir(now), file) {
                Ok(e) => Some(Edit::Model(e)),
                Err(AddError::Listed) => Some(Edit::ReloadToolLibraries),
                Err(e) => return Err(e.text()),
            },
            Change::RemoveLibrary(reference) => now
                .project
                .tool_libraries
                .iter()
                .position(|r| r == reference)
                .and_then(|i| tool_libs::remove_edit(&now.project, i))
                .map(Edit::Model),
        };
        // An edit that changes nothing would be an empty undo step.
        Ok(edit.filter(|e| {
            !matches!(e, Edit::Model(m)
                if fluut_model::edit::apply(&now.project, m).is_ok_and(|(p, _)| p == now.project))
        }))
    }
}

/// `now` showing lengths in `units`.
fn in_units(now: &Snapshot, units: DisplayUnit) -> Cow<'_, Snapshot> {
    if now.project.units == units {
        return Cow::Borrowed(now);
    }
    let mut s = now.clone();
    s.project.units = units;
    Cow::Owned(s)
}

/// Row `key` with the place of its fixture as it is in `now`; any other row
/// as it is. `seen` is the list the window showed.
fn fixture_row(now: &Snapshot, setup: &str, key: &str, seen: &[Fixture]) -> Result<String, String> {
    let row = key
        .strip_prefix("fixtures.")
        .and_then(|k| k.split_once('.'))
        .and_then(|(i, field)| Some((i.parse::<usize>().ok()?, field)));
    let Some((i, field)) = row else {
        return Ok(key.to_owned());
    };
    let list = fluut_model::setup::resolve_setup(&now.project, setup)
        .map(|r| r.fixtures)
        .unwrap_or_default();
    let want = seen.get(i);
    let kinds = |l: &[Fixture]| l.iter().map(Fixture::kind).collect::<Vec<_>>();
    let at = if list.get(i) == want {
        Some(i)
    } else {
        list.iter()
            .position(|f| Some(f) == want)
            // Changed in place since. Removal takes only the very one.
            .or_else(|| (field != "remove" && kinds(&list) == kinds(seen)).then_some(i))
    };
    let at = at
        .filter(|a| *a < list.len())
        .ok_or_else(|| tr("change-fixture-gone"))?;
    Ok(format!("fixtures.{at}.{field}"))
}

/// The id of the Setup, toolpath or artwork just above (`up`) or below `item`.
fn beside(s: &Snapshot, item: &Selection, up: bool) -> Option<String> {
    let ids: Vec<&str> = match item {
        Selection::Setup(_) => s.project.setups.iter().map(|x| x.id.as_str()).collect(),
        Selection::Toolpath(_) | Selection::Half { .. } => {
            return crate::vm::tree::row_beside(s, item, up);
        }
        Selection::Artwork(a) => {
            let setup = s.project.setup(a.sheet.as_deref()?)?;
            setup.artwork.iter().map(|x| x.artwork.as_str()).collect()
        }
        _ => return None,
    };
    let id = match item {
        Selection::Setup(id) => id,
        Selection::Artwork(a) => a.whole_one()?,
        _ => return None,
    };
    let i = ids.iter().position(|x| *x == id)?;
    let j = if up { i.checked_sub(1)? } else { i + 1 };
    ids.get(j).map(|x| (*x).to_owned())
}

/// The folder of the project's file.
fn dir(s: &Snapshot) -> &Path {
    s.path.parent().unwrap_or(Path::new(""))
}

/// Adds and removes picked items of a toolpath's selection field.
pub fn select(toolpath: &str, path: &str, add: Vec<Sel>, remove: Vec<Sel>) -> Edit {
    Edit::Change(Change::Select {
        toolpath: toolpath.to_owned(),
        path: path.to_owned(),
        add,
        remove,
    })
}

/// A new value of row `key` of a Setup.
///
/// # Errors
///
/// A message for display under the row.
pub fn setup_entry(s: &Snapshot, setup: &str, key: &str, text: &str) -> Result<Edit, String> {
    crate::vm::setup::setup_edit(s, setup, key, text)?;
    let fixtures = fluut_model::setup::resolve_setup(&s.project, setup)
        .map(|r| r.fixtures)
        .unwrap_or_default();
    Ok(Edit::Change(Change::Setup {
        setup: setup.to_owned(),
        key: key.to_owned(),
        text: text.to_owned(),
        units: s.project.units,
        fixtures,
    }))
}

/// A new reference or offset of a height.
///
/// # Errors
///
/// A message for display under the field.
pub fn height(
    s: &Snapshot,
    toolpath: &str,
    path: &str,
    reference: Option<&str>,
    offset: Option<&str>,
) -> Result<Edit, String> {
    crate::vm::inspector::height_edit(s, toolpath, path, reference, offset)?;
    Ok(Edit::Change(Change::Height {
        toolpath: toolpath.to_owned(),
        path: path.to_owned(),
        reference: reference.map(str::to_owned),
        offset: offset.map(str::to_owned),
        units: s.project.units,
    }))
}

/// Move up or down.
pub fn step(s: &Snapshot, item: &Selection, up: bool) -> Option<Edit> {
    crate::vm::tree::step_edit(s, item, up)?;
    Some(Edit::Change(Change::Step {
        item: item.clone(),
        up,
        neighbour: beside(s, item, up)?,
    }))
}

/// A row dropped on another.
pub fn drop(s: &Snapshot, item: &Selection, on: &Selection) -> Option<Edit> {
    crate::vm::tree::drop_edit(s, item, on)?;
    Some(Edit::Change(Change::Drop {
        item: item.clone(),
        on: on.clone(),
    }))
}

/// The zero handle dropped on a target.
pub fn zero(s: &Snapshot, setup: &str, key: &str) -> Option<Edit> {
    handles::zero_edit(s, setup, key)?;
    Some(Edit::Change(Change::Zero {
        setup: setup.to_owned(),
        key: key.to_owned(),
    }))
}

/// A handle dragged to a length.
pub fn drag(s: &Snapshot, setup: &str, kind: HandleKind, mm: f64) -> Option<Edit> {
    handles::value_edit(s, setup, kind, mm).ok().flatten()?;
    Some(Edit::Change(Change::Drag {
        setup: setup.to_owned(),
        kind,
        mm,
    }))
}

/// The index dial turned to an angle.
pub fn angle(s: &Snapshot, setup: &str, deg: f64) -> Option<Edit> {
    handles::dial::angle_edit(s, setup, deg)?;
    Some(Edit::Change(Change::Angle {
        setup: setup.to_owned(),
        deg,
    }))
}

/// Something done to the tools of a toolpath; `None` when there is nothing to
/// do.
pub fn tools(s: &Snapshot, toolpath: &str, act: ToolAct) -> Option<Edit> {
    let owner = tool_list::owner(&s.project, toolpath)?;
    let seen = owner.tool_list().unwrap_or_default().to_vec();
    tool_list::act_edit(s, toolpath, &act, &seen)
        .ok()
        .flatten()?;
    Some(Edit::Change(Change::Tools {
        toolpath: toolpath.to_owned(),
        act,
        seen,
    }))
}

/// Adds a tool library file; also whether the project lists it already.
///
/// # Errors
///
/// The file cannot be a reference.
pub fn add_library(s: &Snapshot, file: &Path) -> Result<(Edit, bool), AddError> {
    let listed = match tool_libs::add_edit(&s.project, dir(s), file) {
        Ok(_) => false,
        Err(AddError::Listed) => true,
        Err(e) => return Err(e),
    };
    let change = Change::AddLibrary(file.to_owned());
    Ok((Edit::Change(change), listed))
}

/// Removes the tool library listed at `index`.
pub fn remove_library(s: &Snapshot, index: usize) -> Option<Edit> {
    let reference = s.project.tool_libraries.get(index)?.clone();
    Some(Edit::Change(Change::RemoveLibrary(reference)))
}
