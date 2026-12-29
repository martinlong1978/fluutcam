// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Posts window (spec 05, issue #63): every post the project can use on
//! the left, the one chosen on the right. Opened from the Library tab
//! (**Posts**). What it shows and does is in [`crate::vm::library_posts`];
//! this file paints it.
//!
//! A post, a built-in one too (#226), is edited as text in the system's own editor
//! ([`crate::desktop::open`]); there is no editor here, and no path field.

use super::{UiState, built_in};
use crate::brand::{self, c};
use crate::jobs::{Edit, Jobs};
use crate::text::{data, tr, tr_args};
use crate::vm::built_in::{BuiltInCommand, BuiltIns, Target};
use crate::vm::library_posts::{PostRow, copy_in, delete, destinations, rename_in, rows};
use crate::vm::machines::Destination;
use eframe::egui::{self, RichText};
use fluut_model::library::LayerKind;
use std::path::Path;

/// Height of the list and the details; the window does not grow past it.
const BODY: f32 = 500.0;
/// Room below each for its buttons.
const FOOT: f32 = 40.0;

fn layer_label(layer: LayerKind) -> String {
    tr(match layer {
        LayerKind::BuiltIn => "posts-builtin",
        LayerKind::User => "posts-user",
        LayerKind::Project => "posts-project",
    })
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Where the post's file is, as the details say it.
fn where_stored(row: &PostRow, file: &Path) -> String {
    match row.layer {
        LayerKind::User => tr_args("posts-file-user", &[("file", &file.display().to_string())]),
        _ => {
            let parent = file.parent().and_then(Path::file_name);
            let shown = match parent {
                Some(d) => format!("{}/{}", d.to_string_lossy(), file_name(file)),
                None => file.display().to_string(),
            };
            tr_args("posts-file", &[("file", &shown)])
        }
    }
}

/// What the frame asked for.
#[derive(Default)]
struct Asked {
    pick: Option<String>,
    copy: Option<(usize, Destination)>,
    rename: Option<usize>,
    delete: Option<usize>,
    /// Ask whether to delete the post with this key: a menu's **Delete
    /// post**.
    ask_delete: Option<String>,
    cancel_delete: bool,
    edit: Option<usize>,
    reload: bool,
    close: bool,
    /// A command of a shipped definition, and the row.
    command: Option<(usize, BuiltInCommand)>,
}

/// The file of a post that is one: the user's, the project's or the built-in
/// one.
fn path_of<'a>(row: &'a PostRow, built_ins: &'a BuiltIns) -> Option<&'a Path> {
    match &row.file {
        Some(f) => Some(f),
        None => built_ins.file(&row.id).map(|f| f.path.as_path()),
    }
}

/// What a change of the post `row` is written to, if it can be changed.
fn target(row: &PostRow, built_ins: &BuiltIns) -> Option<Target> {
    if row.layer == LayerKind::BuiltIn {
        built_ins.target(&row.id)
    } else {
        row.file
            .clone()
            .filter(|_| row.editable())
            .map(Target::File)
    }
}

/// The copy buttons of a post, in its pane and on its menu.
fn copy_buttons(ui: &mut egui::Ui, index: usize, row: &PostRow, user: bool, asked: &mut Asked) {
    ui.horizontal_wrapped(|ui| {
        for to in destinations(row) {
            let builtin = row.layer == LayerKind::BuiltIn;
            let (label, help) = match (to, builtin) {
                (Destination::Project, true) => ("posts-make-copy", "built-in-copy-hint-post"),
                (Destination::User, true) => ("posts-make-user-copy", "posts-copy-to-user-help"),
                (Destination::Project, false) => {
                    ("posts-copy-to-project", "posts-copy-to-project-help")
                }
                (Destination::User, false) => ("posts-copy-to-user", "posts-copy-to-user-help"),
            };
            let enabled = to == Destination::Project || user;
            if ui
                .add_enabled(enabled, egui::Button::new(tr(label)))
                .on_hover_text(tr(help))
                .clicked()
            {
                asked.copy = Some((index, to));
            }
        }
    });
}

/// The list of posts, and the copy menus.
fn list(
    ui: &mut egui::Ui,
    rows: &[PostRow],
    selected: Option<&str>,
    user: bool,
    built_ins: &BuiltIns,
    asked: &mut Asked,
) {
    egui::ScrollArea::vertical()
        .id_salt("posts_list")
        .max_height(BODY - FOOT)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for (index, r) in rows.iter().enumerate() {
                let on = selected == Some(r.key.as_str());
                let builtin = r.layer == LayerKind::BuiltIn;
                let file = builtin.then(|| built_ins.file(&r.id)).flatten();
                let item = ui
                    .selectable_label(on, RichText::new(&r.name).strong())
                    .on_hover_text(data(&r.reference));
                if item.clicked() || item.secondary_clicked() {
                    asked.pick = Some(r.key.clone());
                }
                // The buttons of its pane (#72).
                item.context_menu(|ui| {
                    copy_buttons(ui, index, r, user, asked);
                    if target(r, built_ins).is_some() && ui.button(tr("posts-edit-text")).clicked()
                    {
                        asked.edit = Some(index);
                        ui.close();
                    }
                    if r.editable() && ui.button(tr("posts-delete")).clicked() {
                        asked.ask_delete = Some(r.key.clone());
                        ui.close();
                    }
                    let path = path_of(r, built_ins);
                    if let Some(c) = built_in::command_buttons(ui, built_ins, file, path) {
                        asked.command = Some((index, c));
                        ui.close();
                    }
                });
                ui.label(
                    RichText::new(format!("{} · {}", r.reference, layer_label(r.layer)))
                        .small()
                        .weak(),
                );
                if !r.version.is_empty() {
                    ui.label(
                        RichText::new(tr_args("posts-version", &[("version", &r.version)])).small(),
                    );
                }
                if !r.axes.is_empty() {
                    ui.label(
                        RichText::new(tr_args("posts-axes", &[("axes", &r.axes.join(" "))]))
                            .small(),
                    );
                }
                if let Some(b) = &r.untested {
                    ui.label(RichText::new(b).small().color(c(brand::AMBER)));
                }
                built_in::marks(ui, file);
                if r.overridden {
                    ui.label(RichText::new(tr("posts-overridden")).small().weak());
                }
                if !r.problems.is_empty() {
                    ui.label(
                        RichText::new(tr("posts-problem-title"))
                            .small()
                            .color(c(brand::RED)),
                    );
                }
                ui.add_space(6.0);
            }
        });
    ui.separator();
    ui.horizontal(|ui| {
        for (to, label) in [
            (Destination::Project, "posts-new-from"),
            (Destination::User, "posts-new-user-from"),
        ] {
            ui.add_enabled_ui(to == Destination::Project || user, |ui| {
                ui.menu_button(tr(label), |ui| {
                    for (i, r) in rows.iter().enumerate() {
                        let ok = r.problems.is_empty() && !r.is_mixin();
                        if ui.add_enabled(ok, egui::Button::new(&r.name)).clicked() {
                            asked.copy = Some((i, to));
                            ui.close();
                        }
                    }
                });
            });
        }
    });
}

/// The details of the selected post.
fn detail(
    ui: &mut egui::Ui,
    w: &mut crate::vm::library_posts::PostsWindow,
    rows: &[PostRow],
    user: bool,
    built_ins: &BuiltIns,
    asked: &mut Asked,
) {
    let Some(index) = w
        .selected
        .as_ref()
        .and_then(|k| rows.iter().position(|r| &r.key == k))
    else {
        return;
    };
    let row = &rows[index];
    let builtin = row.layer == LayerKind::BuiltIn;
    let file = builtin.then(|| built_ins.file(&row.id)).flatten();
    let changeable = target(row, built_ins).is_some();
    egui::ScrollArea::vertical()
        .id_salt("post_detail")
        .max_height(BODY - FOOT)
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(RichText::new(&row.name).heading());
            match &row.file {
                Some(f) => {
                    ui.label(RichText::new(where_stored(row, f)).weak());
                }
                None => built_in::notes(ui, built_ins, file, "built-in-copy-hint-post"),
            }
            if !row.version.is_empty() {
                ui.label(tr_args("posts-version", &[("version", &row.version)]));
            }
            if !row.axes.is_empty() {
                ui.label(tr_args("posts-axes", &[("axes", &row.axes.join(" "))]));
            }
            if !row.extension.is_empty() {
                ui.label(tr_args("posts-extension", &[("extension", &row.extension)]));
            }
            if let Some(b) = &row.untested {
                ui.label(RichText::new(b).color(c(brand::AMBER)));
            }
            if row.overridden {
                ui.label(RichText::new(tr("posts-overridden")).weak());
            }
            if !row.problems.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(tr("posts-problem-title")).color(c(brand::RED)));
                for line in &row.problems {
                    ui.label(RichText::new(line).monospace().color(c(brand::RED)));
                }
            }
            ui.add_space(6.0);
            copy_buttons(ui, index, row, user, asked);
            let path = path_of(row, built_ins);
            if let Some(c) = built_in::command_buttons(ui, built_ins, file, path) {
                asked.command = Some((index, c));
            }
            // A file that cannot be read has no name to change.
            let renamed = if builtin {
                changeable && row.problems.is_empty() && !row.is_mixin()
            } else {
                row.editable() && !row.version.is_empty()
            };
            if renamed {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    let named = ui.label(tr("posts-name")).id;
                    ui.add(egui::TextEdit::singleline(&mut w.rename_text).desired_width(240.0))
                        .labelled_by(named);
                    let changed = w.rename_text.trim() != row.name;
                    if ui
                        .add_enabled(changed, egui::Button::new(tr("posts-rename")))
                        .clicked()
                    {
                        asked.rename = Some(index);
                    }
                });
                ui.label(RichText::new(tr_args("posts-id-note", &[("id", &row.id)])).weak());
            }
        });
    ui.separator();
    if w.delete.is_some() {
        ui.horizontal_wrapped(|ui| {
            let file = row.file.as_deref().map(file_name).unwrap_or_default();
            ui.label(
                RichText::new(tr_args("posts-delete-ask", &[("file", &data(&file))]))
                    .color(c(brand::AMBER)),
            );
            if ui.button(tr("posts-delete-yes")).clicked() {
                asked.delete = Some(index);
            }
            if ui.button(tr("posts-delete-no")).clicked() {
                asked.cancel_delete = true;
            }
        });
        return;
    }
    ui.horizontal_wrapped(|ui| {
        if changeable
            && ui
                .button(tr("posts-edit-text"))
                .on_hover_text(tr("posts-edit-text-help"))
                .clicked()
        {
            asked.edit = Some(index);
        }
        if row.editable() && ui.button(tr("posts-delete")).clicked() {
            w.delete = Some(row.key.clone());
        }
        if ui
            .button(tr("posts-reload"))
            .on_hover_text(tr("posts-reload-help"))
            .clicked()
        {
            asked.reload = true;
        }
        if ui.button(tr("posts-close")).clicked() {
            asked.close = true;
        }
    });
}

/// The window, while it is open.
pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if !state.library_posts.open {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        state.library_posts.open = false;
        return;
    };
    let dir = snap
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let rows = rows(
        &snap.post_defs,
        &snap.warnings,
        &dir,
        jobs.user_dir.as_deref(),
    );
    let user = jobs.user_dir.is_some();
    let built_ins = built_in::view(jobs, state);
    state.library_posts.sync(&rows);
    let mut keep_open = true;
    let mut asked = Asked::default();
    egui::Window::new(tr("posts-title"))
        .id(egui::Id::new("posts_window"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(true)
        .default_width(820.0)
        .default_pos(ctx.content_rect().center() - egui::vec2(410.0, BODY / 2.0 + 50.0))
        .show(ctx, |ui| {
            let w = &mut state.library_posts;
            ui.horizontal_top(|ui| {
                ui.set_height(BODY);
                ui.vertical(|ui| {
                    ui.set_width(270.0);
                    let selected = w.selected.as_deref();
                    list(ui, &rows, selected, user, &built_ins, &mut asked);
                });
                ui.separator();
                ui.vertical(|ui| {
                    detail(ui, w, &rows, user, &built_ins, &mut asked);
                });
            });
            if let Some((err, text)) = &w.note {
                let colour = if *err { brand::RED } else { brand::GREEN };
                ui.label(RichText::new(text).color(c(colour)));
            }
        });
    apply(jobs, state, &rows, &dir, &built_ins, asked);
    if !keep_open {
        state.library_posts.close();
        built_in::look_again(state);
    }
}

/// Does what the frame asked for.
fn apply(
    jobs: &mut Jobs,
    state: &mut UiState,
    rows: &[PostRow],
    dir: &Path,
    built_ins: &BuiltIns,
    asked: Asked,
) {
    let w = &mut state.library_posts;
    if asked.cancel_delete {
        w.delete = None;
    }
    if let Some(k) = &asked.pick {
        w.select(k);
    }
    if let Some(k) = &asked.ask_delete {
        w.delete = Some(k.clone());
    }
    if let Some(i) = asked.rename
        && let Some(row) = rows.get(i)
    {
        let name = w.rename_text.trim().to_owned();
        let renamed = match target(row, built_ins) {
            Some(t) => rename_in(&t, &name),
            None => Err(tr("posts-read-only")),
        };
        w.note = Some(match renamed {
            Ok(()) => {
                jobs.edit(Edit::ReloadDefinitions);
                (false, tr_args("posts-renamed", &[("name", &data(&name))]))
            }
            Err(why) => (true, tr_args("posts-rename-failed", &[("reason", &why)])),
        });
    }
    if let Some(i) = asked.delete
        && let Some(row) = rows.get(i)
    {
        w.delete = None;
        w.note = Some(match delete(row) {
            Ok(()) => {
                jobs.edit(Edit::ReloadDefinitions);
                (false, tr_args("posts-deleted", &[("id", &data(&row.id))]))
            }
            Err(why) => (true, tr_args("posts-delete-failed", &[("reason", &why)])),
        });
    }
    if let Some(i) = asked.edit
        && let Some(row) = rows.get(i)
        && let Some(t) = target(row, built_ins)
    {
        let file = t.path().to_path_buf();
        // A built-in file that was deleted is written again to be edited.
        if let Target::BuiltIn { builtins, id, .. } = &t
            && !file.exists()
            && let Err(e) = builtins.reset(id)
        {
            log::warn!("cannot write {}: {e}", file.display());
        }
        // Tests do not start the desktop's opener; they read `opened`.
        #[cfg(not(test))]
        let opened = crate::desktop::open(file.as_os_str());
        #[cfg(test)]
        let opened: std::io::Result<()> = Ok(());
        w.note = Some(match opened {
            Ok(()) => (
                false,
                tr_args("posts-opened", &[("file", &file_name(&file))]),
            ),
            Err(e) => (
                true,
                tr_args("posts-open-failed", &[("reason", &e.to_string())]),
            ),
        });
        w.opened = Some(file);
    }
    if asked.reload {
        jobs.edit(Edit::ReloadDefinitions);
        w.note = Some((false, tr("posts-reloaded")));
    }
    if let Some((i, to)) = asked.copy
        && let Some(from) = rows.get(i)
    {
        match copy_in(from, rows, to, dir, jobs.user_dir.as_deref()) {
            Ok(m) => {
                jobs.edit(Edit::ReloadDefinitions);
                let shown = match to {
                    Destination::Project => format!("posts/{}", file_name(&m.file)),
                    Destination::User => m.file.display().to_string(),
                };
                w.note = Some((
                    false,
                    tr_args("posts-made", &[("id", &m.id), ("file", &shown)]),
                ));
                w.select_file = Some(m.file);
            }
            Err(why) => {
                w.note = Some((true, tr_args("posts-make-failed", &[("reason", &why)])));
            }
        }
    }
    if let Some((i, command)) = asked.command
        && let Some(row) = rows.get(i)
    {
        let id = (row.layer == LayerKind::BuiltIn).then_some(row.id.as_str());
        let path = path_of(row, built_ins);
        built_in::run(command, jobs, state, built_ins, id, &row.name, path);
    }
    if asked.close {
        state.library_posts.close();
        built_in::look_again(state);
    }
}

/// The ribbon command **Posts**.
pub fn open(state: &mut UiState) {
    state.library_posts.show();
}
