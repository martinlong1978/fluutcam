// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Templates windows (spec 03 §3.10.6, issue #54): the list of Setup and
//! toolpath templates from every layer, to make a Setup or a toolpath from,
//! and the form that saves the selected Setup or toolpath as a template. No
//! `egui` here.
//!
//! - The list has one row per template id. A template in the project's
//!   `templates/` folder replaces one with the same id in the user folder,
//!   which replaces a built-in one; each row says where it comes from.
//! - Saving writes `templates/<name>.template.toml` beside the project or in
//!   the user folder ([`Destination`], as the Machines, Tools and Posts
//!   windows). The file holds the type and parameters, never the geometry
//!   selection ([`fluut_model::template::save_text`]).

use super::machines::{Destination, Made, destinations_from, slug, write_atomic};
use crate::text::{data, tr, tr_args};
use fluut_model::ToolpathTypeId;
use fluut_model::library::LayerKind;
use fluut_model::project::Project;
use fluut_model::template::{Source, TemplateInfo, save_text};
use std::path::{Path, PathBuf};

/// What a template makes.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Kind {
    /// A Setup with its toolpaths.
    Setup,
    /// One toolpath.
    Toolpath,
}

/// One template of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct TemplateRow {
    /// `id@major.minor`: what the job that applies it is given. Unique.
    pub reference: String,
    pub id: String,
    pub name: String,
    /// `None` for a template that does not load.
    pub kind: Option<Kind>,
    pub toolpath_type: Option<ToolpathTypeId>,
    pub layer: LayerKind,
    /// The file; `None` for a built-in template.
    pub file: Option<PathBuf>,
    /// Why it cannot be applied.
    pub problem: Option<String>,
}

/// The rows, lowest layer first (built-in, user folder, project), then by
/// name.
pub fn rows(infos: &[TemplateInfo]) -> Vec<TemplateRow> {
    infos
        .iter()
        .map(|t| TemplateRow {
            reference: t.reference.clone(),
            id: t.id.clone(),
            name: data(&t.name),
            kind: match t.kind.as_deref() {
                Some("setup") => Some(Kind::Setup),
                Some("toolpath") => Some(Kind::Toolpath),
                _ => None,
            },
            toolpath_type: t.toolpath_type.as_deref().and_then(ToolpathTypeId::parse),
            layer: t.layer,
            file: (t.layer != LayerKind::BuiltIn).then(|| PathBuf::from(&t.source)),
            problem: t.problem.clone(),
        })
        .collect()
}

/// What a template is saved from.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum From {
    /// A Setup (by id) with its toolpaths.
    Setup(String),
    /// A toolpath (by id).
    Toolpath(String),
}

impl From {
    fn source(&self) -> Source<'_> {
        match self {
            From::Setup(id) => Source::Setup(id),
            From::Toolpath(id) => Source::Toolpath(id),
        }
    }

    /// The name of the object, which the template starts with.
    pub fn name_in(&self, project: &Project) -> Option<String> {
        match self {
            From::Setup(id) => project.setup(id).map(|s| s.name.clone()),
            From::Toolpath(id) => project.toolpath(id).map(|(_, t)| t.name.clone()),
        }
        .map(data)
    }
}

/// Where a new template can go: either folder, as for a copy of a built-in
/// definition in the other windows.
pub fn destinations() -> Vec<Destination> {
    destinations_from(LayerKind::BuiltIn)
}

/// The one command **Save as template** runs: writes a template made from
/// `from` named `name` in the folder `to` names, as `templates/<name>.template.toml`
/// with the id `user/<name>` (then `-2`, … when the id or the file is taken).
/// `user` is the user folder, if there is one.
pub fn save(
    project: &Project,
    from: &From,
    name: &str,
    to: Destination,
    dir: &Path,
    user: Option<&Path>,
    rows: &[TemplateRow],
) -> Result<Made, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("templates-name-empty"));
    }
    let base = match to {
        Destination::Project => dir,
        Destination::User => user.ok_or_else(|| tr("machines-no-user-folder"))?,
    };
    let folder = base.join("templates");
    let word = slug(name);
    let (id, file) = (1..)
        .map(|n| {
            let w = if n == 1 {
                word.clone()
            } else {
                format!("{word}-{n}")
            };
            (
                format!("user/{w}"),
                folder.join(format!("{w}.template.toml")),
            )
        })
        .find(|(id, f)| !rows.iter().any(|r| &r.id == id) && !f.exists())
        .expect("a free name");
    let text = save_text(project, from.source(), &id, name).map_err(|e| e.msg)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    write_atomic(&file, &text).map_err(|e| e.to_string())?;
    Ok(Made { id, file })
}

/// That the heights which are tied to the model are not in a template of
/// `from`, by name; `None` when there are none.
pub fn untied_text(project: &Project, from: &From) -> Option<String> {
    let all = fluut_model::template::tied_heights(project, from.source());
    let list: Vec<String> = all
        .iter()
        .map(|(toolpath, field)| {
            let m = ToolpathTypeId::ALL
                .iter()
                .find_map(|t| fluut_model::Params::meta(*t, field));
            let row = m.map_or_else(|| data(field), crate::text::field_label);
            tr_args(
                "templates-untied-row",
                &[("height", &row), ("toolpath", &data(toolpath))],
            )
        })
        .collect();
    (!list.is_empty()).then(|| tr_args("templates-untied", &[("heights", &list.join(", "))]))
}

/// The form of **Save as template**.
#[derive(Clone, PartialEq, Debug)]
pub struct SaveForm {
    pub from: From,
    pub name: String,
    pub to: Destination,
    /// What was written, once saved: the form then shows it with Close.
    pub done: Option<String>,
}

/// What the windows are waiting for.
#[derive(Clone, Debug, Default)]
pub struct TemplatesWindow {
    /// The list of templates is shown.
    pub open: bool,
    /// The row chosen, by reference.
    pub selected: Option<String>,
    /// The Setup a toolpath template adds to: the one shown when the window
    /// was opened.
    pub setup: Option<String>,
    /// The save form, while it is open.
    pub save: Option<SaveForm>,
    /// The file the last save wrote (tests read it).
    pub saved: Option<PathBuf>,
    /// The result of the last action: `(is error, text)`.
    pub note: Option<(bool, String)>,
}

impl TemplatesWindow {
    /// Opens the list. `setup` is the Setup a toolpath is added to.
    pub fn show(&mut self, setup: Option<String>) {
        self.open = true;
        self.setup = setup;
        self.note = None;
    }

    /// Opens the form to save `from`, starting from its name.
    pub fn start_save(&mut self, from: From, project: &Project) {
        let name = from.name_in(project).unwrap_or_default();
        self.save = Some(SaveForm {
            from,
            name,
            to: Destination::Project,
            done: None,
        });
        self.note = None;
    }

    /// Once per frame: keeps the selection on a row.
    pub fn sync(&mut self, rows: &[TemplateRow]) {
        if self
            .selected
            .as_ref()
            .is_none_or(|k| !rows.iter().any(|r| &r.reference == k))
        {
            self.selected = rows.first().map(|r| r.reference.clone());
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.note = None;
    }
}

#[cfg(test)]
mod tests;
