// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Posts window of the Library tab (spec 05, issue #63): every post the
//! project can use, where it comes from, its version, the machine axes it
//! supports and the untested badge the post list shows (#88). No `egui`
//! here.
//!
//! - A built-in post is changed in its file in the user folder (#226): it is
//!   opened in the text editor, or renamed. A copy goes to the project's
//!   `posts/` folder or the user folder, as in the Machines window
//!   ([`super::machines::Destination`]).
//! - A post of the project or the user folder can be renamed (its display
//!   name; the id stays, so machines that name it still find it), deleted,
//!   and opened in the system's text editor. There is no editor in the
//!   window: after the file changes, **Reload** reads the definitions again.
//! - A post that does not load shows what the loader says, with the line of
//!   the file where it names one. A file that cannot be read at all is a
//!   row of its own.

use super::built_in::{Target, WriteError};
use super::machines::{Destination, Made, destinations_from, exact, same_file, slug, store_upto};
use crate::posts::{badge, choice};
use crate::text::{data, tr, tr_args};
use fluut_model::library::{Entry, LayerKind};
use fluut_model::post_file;
use fluut_model::{ChangedFile, Diagnostic};
use fluut_post::builtin::BUILTIN_POSTS;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// One post of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct PostRow {
    /// Where it came from: the id for a built-in post, else the file path.
    /// Unique.
    pub key: String,
    pub id: String,
    pub version: String,
    /// `id@major`.
    pub reference: String,
    /// Its name, or its id when it has none.
    pub name: String,
    pub layer: LayerKind,
    /// A post of a nearer layer has the same id and version, so projects use
    /// that one.
    pub overridden: bool,
    /// The file; `None` for a built-in post.
    pub file: Option<PathBuf>,
    /// The changed file of a built-in post (#226).
    pub changed: Option<Arc<ChangedFile>>,
    /// The machine axes it writes: `X`, `Y`, `Z` and its rotary letters.
    pub axes: Vec<String>,
    /// The extension of the programs it writes.
    pub extension: String,
    /// The badge of a post no one has run, if it is one.
    pub untested: Option<String>,
    /// Why it does not load, one line each (the file's own line where the
    /// loader names it). Empty when it loads.
    pub problems: Vec<String>,
}

impl PostRow {
    /// A part of posts, and no post: it is not copied.
    pub fn is_mixin(&self) -> bool {
        self.layer == LayerKind::BuiltIn && self.id.contains("/mixin/")
    }

    /// The post file can be changed.
    pub fn editable(&self) -> bool {
        self.layer != LayerKind::BuiltIn && self.file.is_some()
    }
}

/// The text before `": "` in a load finding is the file; `None` when the
/// finding is not about a post file.
fn broken_post(d: &Diagnostic) -> Option<(&str, &str)> {
    // A built-in post with an error has its entry.
    if !d.code.starts_with("def.") || d.code.starts_with("def.builtin.") {
        return None;
    }
    let end = d.message.find(".post.toml")? + ".post.toml".len();
    let (file, rest) = d.message.split_at(end);
    let text = rest.strip_prefix(": ")?;
    Some((file, text))
}

fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .map(str::to_owned)
        .collect()
}

/// The rows: built-in posts first, then the user's, then the project's, each
/// by id. `defs` are the post definitions of the library; `warnings` are the
/// load findings (they name the post files that could not be read);
/// `project` and `user` are the folders, to say where such a file is.
pub fn rows(
    defs: &[Entry],
    warnings: &[Diagnostic],
    project: &Path,
    user: Option<&Path>,
) -> Vec<PostRow> {
    let mut v: Vec<PostRow> = defs
        .iter()
        .filter_map(|e| {
            let store = store_upto(defs, e.layer);
            let r = exact(&e.def.id, e.def.version);
            let builtin = e.layer == LayerKind::BuiltIn;
            let mixin = e.def.id.contains("/mixin/");
            let loaded = choice(&store, &r);
            // The mixins load only inside a post. A changed built-in one has
            // a row, so that it can be looked at and reset (#226).
            let changed_mixin = mixin && builtin && e.def.changed.is_some();
            if loaded.is_err() && mixin && !changed_mixin {
                return None;
            }
            let name = e
                .def
                .table
                .get("name")
                .and_then(|n| n.as_str())
                .filter(|n| !n.is_empty())
                .unwrap_or(&e.def.id)
                .to_owned();
            let (axes, extension, untested, problems) = match loaded {
                Ok(c) => {
                    let mut axes: Vec<String> = ["X", "Y", "Z"].map(str::to_owned).to_vec();
                    axes.extend(c.rotary.iter().map(|l| l.as_str().to_owned()));
                    let one = std::slice::from_ref(&c);
                    let untested = badge(one, &c.id);
                    (axes, c.extension, untested, Vec::new())
                }
                // A mixin without an error is no post, and is not refused.
                Err(_) if changed_mixin => {
                    let error = e.def.changed.as_ref().and_then(|c| c.error.as_deref());
                    let problems = error.map(lines).unwrap_or_default();
                    (Vec::new(), String::new(), None, problems)
                }
                Err(why) => (Vec::new(), String::new(), None, lines(&why)),
            };
            Some(PostRow {
                key: e.source.clone(),
                id: e.def.id.clone(),
                version: e.def.version.to_string(),
                reference: format!("{}@{}", e.def.id, e.def.version.major),
                name: data(name),
                layer: e.layer,
                overridden: defs.iter().any(|o| {
                    o.layer > e.layer && o.def.id == e.def.id && o.def.version == e.def.version
                }),
                file: (!builtin).then(|| PathBuf::from(&e.source)),
                changed: e.def.changed.clone(),
                axes,
                extension,
                untested,
                problems,
            })
        })
        .collect();
    // Files the library could not read: a row each, with the finding.
    for d in warnings {
        let Some((file, text)) = broken_post(d) else {
            continue;
        };
        if v.iter().any(|r| r.key == file) {
            continue;
        }
        let path = PathBuf::from(file);
        let layer = if user.is_some_and(|u| path.starts_with(u)) && !path.starts_with(project) {
            LayerKind::User
        } else {
            LayerKind::Project
        };
        let stem = path
            .file_name()
            .map(|n| {
                n.to_string_lossy()
                    .trim_end_matches(".post.toml")
                    .to_owned()
            })
            .unwrap_or_default();
        v.push(PostRow {
            key: file.to_owned(),
            id: stem.clone(),
            version: String::new(),
            reference: stem.clone(),
            name: data(stem),
            layer,
            overridden: false,
            file: Some(path),
            changed: None,
            axes: Vec::new(),
            extension: String::new(),
            untested: None,
            problems: lines(text),
        });
    }
    v.sort_by(|a, b| (a.layer, &a.id, &a.version).cmp(&(b.layer, &b.id, &b.version)));
    v
}

/// Where a copy of `from` can go.
pub fn destinations(from: &PostRow) -> Vec<Destination> {
    // A file that does not load cannot be copied as a post.
    if from.problems.is_empty() && !from.is_mixin() {
        destinations_from(from.layer)
    } else {
        Vec::new()
    }
}

/// The text of a post's file; for a built-in post, the changed file or the
/// embedded one.
fn post_text(from: &PostRow) -> Result<String, String> {
    match (&from.file, &from.changed) {
        (Some(f), _) => std::fs::read_to_string(f).map_err(|e| e.to_string()),
        (None, Some(c)) => Ok(c.text.clone()),
        (None, None) => BUILTIN_POSTS
            .iter()
            .find(|(id, _)| *id == from.id)
            .map(|(_, t)| (*t).to_owned())
            .ok_or_else(|| from.id.clone()),
    }
}

/// The one command the Posts window's copy buttons and menus share: a copy
/// of `from` in the folder `to` names. `user` is the user folder, if there is
/// one.
pub fn copy_in(
    from: &PostRow,
    rows: &[PostRow],
    to: Destination,
    project: &Path,
    user: Option<&Path>,
) -> Result<Made, String> {
    match (to, user) {
        (Destination::Project, _) => copy_to(from, rows, project),
        (Destination::User, Some(u)) => copy_to(from, rows, u),
        (Destination::User, None) => Err(tr("machines-no-user-folder")),
    }
}

/// Writes a copy of `from` in `dir/posts/`. The id is `user/<name>-copy`
/// (then `-copy-2`, …), free among `rows` and as a file.
fn copy_to(from: &PostRow, rows: &[PostRow], dir: &Path) -> Result<Made, String> {
    let last = from.id.rsplit('/').next().unwrap_or(&from.id);
    let base = format!("{}-copy", slug(last));
    let folder = dir.join("posts");
    let (id, file) = (1..)
        .map(|n| {
            let word = if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            };
            (
                format!("user/{word}"),
                folder.join(format!("{word}.post.toml")),
            )
        })
        .find(|(id, f)| !rows.iter().any(|r| &r.id == id) && !f.exists())
        .expect("a free name");
    let name = tr_args("posts-copy-name", &[("name", &from.name)]);
    let text = post_file::copy_text(&post_text(from)?, &id, &name)?;
    std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)
        .and_then(|mut f| std::io::Write::write_all(&mut f, text.as_bytes()))
        .map_err(|e| e.to_string())?;
    Ok(Made { id, file })
}

/// The file of an editable post, or why it cannot be changed.
fn editable_file(row: &PostRow) -> Result<&PathBuf, String> {
    row.file
        .as_ref()
        .filter(|_| row.editable())
        .ok_or_else(|| tr("posts-read-only"))
}

/// Gives the post a new display name. The name is trimmed and may not be
/// empty.
pub fn rename(row: &PostRow, name: &str) -> Result<(), String> {
    rename_in(&Target::File(editable_file(row)?.clone()), name)
}

/// [`rename`] of the post at `target`.
pub fn rename_in(target: &Target, name: &str) -> Result<(), String> {
    let name = name.trim();
    if name.is_empty() {
        return Err(tr("posts-name-empty"));
    }
    let text = target.read()?;
    let new = post_file::set_name(&text, name)?;
    target.write(&text, &new).map_err(|e| match e {
        WriteError::Changed => tr("built-in-changed-outside"),
        WriteError::Failed(why) => why,
    })
}

/// Deletes the post's file.
pub fn delete(row: &PostRow) -> Result<(), String> {
    let file = editable_file(row)?;
    std::fs::remove_file(file).map_err(|e| e.to_string())
}

/// What the window is waiting for.
#[derive(Clone, Debug, Default)]
pub struct PostsWindow {
    pub open: bool,
    /// The row shown, by key.
    pub selected: Option<String>,
    /// Select the row of this file, once the library has read it.
    pub select_file: Option<PathBuf>,
    /// The text of the rename field, and the row it is for.
    pub rename_text: String,
    pub rename_for: Option<String>,
    /// Waiting for "Delete this post?": the row's key.
    pub delete: Option<String>,
    /// The file the last **Open in text editor** named (the window passes
    /// it to the desktop; tests read it).
    pub opened: Option<PathBuf>,
    /// The result of the last action: `(is error, text)`.
    pub note: Option<(bool, String)>,
}

impl PostsWindow {
    pub fn show(&mut self) {
        self.open = true;
    }

    /// Once per frame: follows a pending selection, keeps the selection on
    /// a row and fills the rename field when another row is shown.
    pub fn sync(&mut self, rows: &[PostRow]) {
        if let Some(f) = &self.select_file
            && let Some(row) = rows
                .iter()
                .find(|r| r.file.as_deref().is_some_and(|x| same_file(x, f)))
        {
            let key = row.key.clone();
            self.select_file = None;
            let note = self.note.take();
            self.select(&key);
            self.note = self.note.take().or(note);
        }
        if self
            .selected
            .as_ref()
            .is_none_or(|k| !rows.iter().any(|r| &r.key == k))
        {
            self.selected = rows.first().map(|r| r.key.clone());
        }
        if self.rename_for != self.selected {
            self.rename_for.clone_from(&self.selected);
            self.rename_text = self
                .selected
                .as_ref()
                .and_then(|k| rows.iter().find(|r| &r.key == k))
                .map(|r| r.name.clone())
                .unwrap_or_default();
        }
    }

    pub fn select(&mut self, key: &str) {
        if self.selected.as_deref() != Some(key) {
            self.selected = Some(key.to_owned());
            self.delete = None;
            self.note = None;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.delete = None;
        self.note = None;
    }
}

#[cfg(test)]
mod tests;
