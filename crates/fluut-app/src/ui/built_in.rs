// SPDX-License-Identifier: MIT OR Apache-2.0

//! What the Machines, Posts and Tools windows share for the definitions that
//! FluutCAM ships (#226): the marks, the commands, the question before a
//! reset, and the window that shows the differences from the original. What
//! the commands do and when is in [`crate::vm::built_in`]; this file paints.

use super::UiState;
use crate::brand::{self, c};
use crate::jobs::{Edit, Jobs};
use crate::text::{data, tr, tr_args};
use crate::vm::built_in::{BuiltInCommand, BuiltIns, DiffLine, LineKind, commands, diff, is_newer};
use eframe::egui::{self, RichText};
use fluut_core::builtins::{BuiltinFile, Builtins};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// The question before a file is replaced by the original.
#[derive(Clone, Debug)]
struct Question {
    id: String,
    name: String,
}

/// The differences of one file, worked out once for each text.
#[derive(Clone, Debug, Default)]
struct Differences {
    id: String,
    original: Arc<str>,
    text: String,
    lines: Arc<Vec<DiffLine>>,
}

#[derive(Clone, Debug, Default)]
pub struct BuiltInUi {
    question: Option<Question>,
    /// The definition whose differences are shown.
    pub differences: Option<String>,
    shown: Differences,
    /// The `built-in` folder looked at, and why it cannot be written to.
    probe: Option<(PathBuf, Option<String>)>,
    #[cfg(test)]
    failing: Option<String>,
}

impl BuiltInUi {
    /// As if the `built-in` folder of `jobs` could not be written to.
    #[cfg(test)]
    pub(crate) fn fail_writes(&mut self, why: &str) {
        self.failing = Some(why.to_owned());
    }

    /// A question waits for an answer.
    pub fn asks(&self) -> bool {
        self.question.is_some()
    }
}

/// The shipped definitions as the windows see them now.
pub fn view(jobs: &Jobs, state: &mut UiState) -> BuiltIns {
    let Some(snap) = &jobs.snapshot else {
        return BuiltIns::default();
    };
    let files = snap.built_in_files.clone();
    let user = jobs.user_dir.as_deref().filter(|_| !files.is_empty());
    let why = user.and_then(|u| {
        let ui = &mut state.built_in_ui;
        // Looked at once for a folder, and again when a window is opened.
        if ui.probe.as_ref().is_none_or(|(p, _)| p != u) {
            ui.probe = Some((u.to_owned(), Builtins::in_user_dir(u).write_error()));
        }
        ui.probe.as_ref().and_then(|(_, why)| why.clone())
    });
    #[cfg(test)]
    let why = state.built_in_ui.failing.clone().or(why);
    BuiltIns::new(files, jobs.user_dir.as_deref(), why.as_deref())
}

/// Looks at the folder again the next time it is needed.
pub fn look_again(state: &mut UiState) {
    state.built_in_ui.probe = None;
}

/// The marks of a changed definition, for its row in a list and its pane.
pub fn marks(ui: &mut egui::Ui, file: Option<&BuiltinFile>) {
    let Some(f) = file.filter(|f| f.state.is_changed()) else {
        return;
    };
    ui.horizontal(|ui| {
        let small = |id: &str, colour| RichText::new(tr(id)).small().color(c(colour));
        ui.label(small("built-in-changed", brand::AMBER));
        if is_newer(f) {
            ui.label(small("built-in-newer", brand::AMBER));
        }
        if f.problem.is_some() {
            ui.label(small("built-in-error", brand::RED));
        }
    });
}

/// The buttons of the commands of a definition: in its pane and on the menu
/// of its row. `path` is its file, if it has one.
pub fn command_buttons(
    ui: &mut egui::Ui,
    built_ins: &BuiltIns,
    file: Option<&BuiltinFile>,
    path: Option<&Path>,
) -> Option<BuiltInCommand> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        for (command, enabled) in commands(file, built_ins.off.is_none()) {
            if command == BuiltInCommand::ShowInFolder && path.is_none() {
                continue;
            }
            let button = egui::Button::new(tr(command.label_id()));
            if ui
                .add_enabled(enabled, button)
                .on_hover_text(tr(command.help_id()))
                .clicked()
            {
                asked = Some(command);
            }
        }
    });
    asked
}

/// Where the file is, why editing is off, the newer original and the hint
/// that a copy is the better way (`hint`), for the pane of a built-in
/// definition.
pub fn notes(ui: &mut egui::Ui, built_ins: &BuiltIns, file: Option<&BuiltinFile>, hint: &str) {
    if let Some(f) = file
        && let Some(folder) = &built_ins.folder
    {
        // As it is below the user folder, the same on every system.
        let below = f.path.strip_prefix(folder.folder()).unwrap_or(&f.path);
        let parts: Vec<_> = below
            .components()
            .map(|p| p.as_os_str().to_string_lossy())
            .collect();
        let shown = format!("built-in/{}", parts.join("/"));
        let text = tr_args("built-in-file", &[("file", &shown)]);
        ui.label(RichText::new(text).weak())
            .on_hover_text(data(f.path.display().to_string()));
    }
    let amber = |ui: &mut egui::Ui, text: String| {
        ui.add(egui::Label::new(RichText::new(text).color(c(brand::AMBER))).wrap());
    };
    if let Some(off) = &built_ins.off {
        amber(ui, off.clone());
    }
    marks(ui, file);
    if file.is_some_and(is_newer) {
        amber(ui, tr("built-in-newer-note"));
    }
    if built_ins.off.is_none() {
        ui.add(egui::Label::new(RichText::new(tr(hint)).weak()).wrap());
    }
}

/// Says in each open window what a command did.
fn tell(state: &mut UiState, error: bool, text: String) {
    let note = Some((error, text));
    if state.machines.open {
        state.machines.note.clone_from(&note);
    }
    if state.library_tools.open {
        state.library_tools.note.clone_from(&note);
    }
    if state.library_posts.open {
        state.library_posts.note = note;
    }
}

/// Reads the definitions again, at once; the watch would do it later.
fn reload(jobs: &mut Jobs) {
    jobs.edit(Edit::ReloadDefinitions);
    jobs.edit(Edit::ReloadToolLibraries);
}

/// Runs `command` on the definition that is called `name`: `id` when
/// FluutCAM ships it, `path` its file.
pub fn run(
    command: BuiltInCommand,
    jobs: &mut Jobs,
    state: &mut UiState,
    built_ins: &BuiltIns,
    id: Option<&str>,
    name: &str,
    path: Option<&Path>,
) {
    match (command, id) {
        (BuiltInCommand::ShowInFolder, _) => {
            if let Some(folder) = path.and_then(Path::parent) {
                state.data_folder.open(folder);
            }
        }
        (BuiltInCommand::Differences, Some(id)) => {
            state.built_in_ui.differences = Some(id.to_owned());
        }
        (BuiltInCommand::Reset | BuiltInCommand::TakeNew, Some(id)) => {
            state.built_in_ui.question = Some(Question {
                id: id.to_owned(),
                name: name.to_owned(),
            });
        }
        (BuiltInCommand::KeepMine, Some(id)) => {
            let Some(folder) = &built_ins.folder else {
                return;
            };
            match folder.keep_mine(id) {
                Ok(()) => {
                    reload(jobs);
                    tell(state, false, tr_args("built-in-kept", &[("name", name)]));
                }
                Err(e) => tell(
                    state,
                    true,
                    tr_args("built-in-failed", &[("reason", &e.to_string())]),
                ),
            }
        }
        (_, None) => {}
    }
}

/// Drops what was typed for `id`: its file is replaced.
fn discard(state: &mut UiState, id: &str) {
    let of = |o: &Option<crate::vm::built_in::Opened>| {
        matches!(o, Some(o) if matches!(&o.target,
            crate::vm::built_in::Target::BuiltIn { id: x, .. } if x == id))
    };
    if let Some(e) = state.machines.editor.as_mut().filter(|e| of(&e.built_in)) {
        e.discard_changes();
    }
    if let Some(e) = state
        .library_tools
        .editor
        .as_mut()
        .filter(|e| of(&e.built_in))
    {
        e.discard_changes();
    }
    // The name field is filled again.
    state.library_posts.rename_for = None;
}

fn question(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, built_ins: &BuiltIns) {
    let Some(q) = state.built_in_ui.question.clone() else {
        return;
    };
    let mut yes = false;
    let mut no = false;
    egui::Window::new(tr("built-in-ask-title"))
        .id(egui::Id::new("built_in_question"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(tr_args("built-in-ask", &[("name", &q.name)]));
            ui.horizontal(|ui| {
                yes = ui.button(tr("built-in-ask-yes")).clicked();
                no = ui.button(tr("built-in-ask-no")).clicked();
            });
        });
    if yes {
        state.built_in_ui.question = None;
        let done = match &built_ins.folder {
            Some(folder) => folder.reset(&q.id).map_err(|e| e.to_string()),
            None => Err(tr("built-in-off-no-folder")),
        };
        match done {
            Ok(()) => {
                discard(state, &q.id);
                reload(jobs);
                tell(
                    state,
                    false,
                    tr_args("built-in-reset-done", &[("name", &q.name)]),
                );
            }
            Err(why) => tell(state, true, tr_args("built-in-failed", &[("reason", &why)])),
        }
    } else if no {
        state.built_in_ui.question = None;
    }
}

fn line(ui: &mut egui::Ui, l: &DiffLine) {
    let n = |n: Option<usize>| n.map_or_else(String::new, |n| n.to_string());
    let text = format!(
        "{:>4} {:>4} {} {}",
        n(l.old),
        n(l.new),
        l.kind.mark(),
        l.text
    );
    let mut text = RichText::new(data(&text)).monospace();
    match l.kind {
        LineKind::Removed => text = text.color(c(brand::RED)),
        LineKind::Added => text = text.color(c(brand::GREEN)),
        LineKind::Same => {}
    }
    ui.add(egui::Label::new(text).selectable(true).extend());
}

/// The window with the differences, read only.
fn differences(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, built_ins: &BuiltIns) {
    let Some(id) = state.built_in_ui.differences.clone() else {
        return;
    };
    let Some(f) = built_ins.file(&id) else {
        state.built_in_ui.differences = None;
        return;
    };
    let shown = &mut state.built_in_ui.shown;
    if shown.id != id || shown.original != f.original || shown.text != f.text() {
        *shown = Differences {
            id: id.clone(),
            original: f.original.clone(),
            text: f.text().to_owned(),
            lines: Arc::new(diff(&f.original, f.text())),
        };
    }
    let lines = shown.lines.clone();
    let mut keep_open = true;
    let mut close = false;
    let mut asked = None;
    egui::Window::new(tr("built-in-diff-title"))
        .id(egui::Id::new("built_in_differences"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(true)
        .default_size(egui::vec2(820.0, 560.0))
        .default_pos(ctx.content_rect().center() - egui::vec2(410.0, 320.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(tr_args("built-in-diff-of", &[("name", &data(&id))])).heading());
            if lines.iter().all(|l| l.kind == LineKind::Same) {
                ui.label(tr("built-in-diff-same"));
            } else {
                ui.label(RichText::new(tr("built-in-diff-legend")).weak());
            }
            if let Some(p) = &f.problem {
                ui.add(egui::Label::new(RichText::new(data(p)).color(c(brand::RED))).wrap());
            }
            ui.horizontal(|ui| {
                for (command, enabled) in commands(Some(f), built_ins.off.is_none()) {
                    if command != BuiltInCommand::Differences {
                        let button = egui::Button::new(tr(command.label_id()));
                        if ui
                            .add_enabled(enabled, button)
                            .on_hover_text(tr(command.help_id()))
                            .clicked()
                        {
                            asked = Some(command);
                        }
                    }
                }
                close = ui.button(tr("built-in-diff-close")).clicked();
            });
            ui.separator();
            egui::ScrollArea::both()
                .id_salt("built_in_diff_lines")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 0.0;
                    for l in lines.iter() {
                        line(ui, l);
                    }
                });
        });
    if let Some(command) = asked {
        let path = f.path.clone();
        run(command, jobs, state, built_ins, Some(&id), &id, Some(&path));
    }
    if close || !keep_open {
        state.built_in_ui.differences = None;
    }
}

/// The question and the differences, over the windows that opened them.
pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if state.built_in_ui.question.is_none() && state.built_in_ui.differences.is_none() {
        return;
    }
    let built_ins = view(jobs, state);
    differences(ctx, jobs, state, &built_ins);
    question(ctx, jobs, state, &built_ins);
}
