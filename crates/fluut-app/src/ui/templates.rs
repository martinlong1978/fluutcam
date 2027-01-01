// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Templates windows (spec 03 §3.10.6, issue #54): the list of templates
//! to make a Setup or toolpath from, and the form that saves the selected
//! Setup or toolpath as one. Opened by the commands **New from template** and
//! **Save as template**, which the ribbon, the context menus and the inspector
//! share. What they show and do is in [`crate::vm::templates`]; this file
//! paints it. There is no path field: the folder is a choice of two.

use super::UiState;
use crate::brand::{self, c};
use crate::jobs::{JobKind, Jobs};
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::machines::Destination;
use crate::vm::templates::{From, Kind, TemplateRow, destinations, rows};
use eframe::egui::{self, RichText};
use fluut_model::library::LayerKind;
use std::path::Path;

const BODY: f32 = 360.0;

fn layer_label(layer: LayerKind) -> String {
    tr(match layer {
        LayerKind::BuiltIn => "templates-builtin",
        LayerKind::User => "templates-user",
        LayerKind::Project => "templates-project",
    })
}

fn kind_label(r: &TemplateRow) -> String {
    match (r.kind, r.toolpath_type) {
        (Some(Kind::Setup), _) => tr("templates-kind-setup"),
        (Some(Kind::Toolpath), t) => {
            let ty = t.map_or_else(String::new, |t| {
                tr(&format!("toolpath-type-{}", t.as_str()))
            });
            tr_args("templates-kind-toolpath", &[("type", &ty)])
        }
        (None, _) => tr("templates-kind-broken"),
    }
}

/// Where the template's file is, as the details say it.
fn where_from(r: &TemplateRow, project: &Path) -> String {
    match &r.file {
        None => tr("templates-builtin-note"),
        Some(f) => {
            // The project's files are shown from the project folder; the user
            // folder's by their whole path.
            let shown = match (r.layer, f.strip_prefix(project)) {
                (LayerKind::Project, Ok(rel)) => rel.to_string_lossy().replace('\\', "/"),
                _ => f.display().to_string(),
            };
            tr_args("templates-file", &[("file", &shown)])
        }
    }
}

/// The templates window, while it is open.
pub fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    show_list(ctx, jobs, state);
    show_save(ctx, jobs, state);
}

fn show_list(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    if !state.templates.open {
        return;
    }
    let Some(snap) = jobs.snapshot.clone() else {
        state.templates.open = false;
        return;
    };
    let dir = snap
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let rows = rows(&snap.templates);
    state.templates.sync(&rows);
    let setup_name = state
        .templates
        .setup
        .as_ref()
        .and_then(|s| snap.project.setup(s))
        .map(|s| crate::text::data(&s.name));
    let busy = jobs.is_busy();
    let mut keep_open = true;
    let mut apply: Option<usize> = None;
    let mut pick: Option<String> = None;
    egui::Window::new(tr("templates-title"))
        .id(egui::Id::new("templates_window"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(true)
        .default_width(700.0)
        .default_pos(ctx.content_rect().center() - egui::vec2(350.0, BODY / 2.0 + 50.0))
        .show(ctx, |ui| {
            ui.label(RichText::new(tr("templates-help")).weak());
            ui.separator();
            if rows.is_empty() {
                ui.label(tr("templates-empty"));
                return;
            }
            let w = &state.templates;
            ui.horizontal_top(|ui| {
                ui.set_height(BODY);
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    egui::ScrollArea::vertical()
                        .id_salt("templates_list")
                        .max_height(BODY)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            for r in &rows {
                                let on = w.selected.as_deref() == Some(r.reference.as_str());
                                if ui
                                    .selectable_label(on, RichText::new(&r.name).strong())
                                    .clicked()
                                {
                                    pick = Some(r.reference.clone());
                                }
                                ui.label(
                                    RichText::new(format!(
                                        "{} · {}",
                                        r.reference,
                                        layer_label(r.layer)
                                    ))
                                    .small()
                                    .weak(),
                                );
                                ui.label(RichText::new(kind_label(r)).small());
                                if r.problem.is_some() {
                                    ui.label(
                                        RichText::new(tr("templates-problem-title"))
                                            .small()
                                            .color(c(brand::RED)),
                                    );
                                }
                                ui.add_space(6.0);
                            }
                        });
                });
                ui.separator();
                ui.vertical(|ui| {
                    let Some(i) = w
                        .selected
                        .as_ref()
                        .and_then(|k| rows.iter().position(|r| &r.reference == k))
                    else {
                        return;
                    };
                    let r = &rows[i];
                    ui.label(RichText::new(&r.name).heading());
                    ui.label(RichText::new(kind_label(r)));
                    ui.label(RichText::new(layer_label(r.layer)).weak());
                    ui.label(RichText::new(where_from(r, &dir)).weak());
                    if let Some(p) = &r.problem {
                        ui.add_space(4.0);
                        ui.label(RichText::new(tr("templates-problem-title")).color(c(brand::RED)));
                        ui.label(RichText::new(p).monospace().color(c(brand::RED)));
                    }
                    ui.add_space(8.0);
                    let (label, help, ok) = match r.kind {
                        Some(Kind::Setup) => (
                            tr("templates-make-setup"),
                            tr("templates-make-setup-help"),
                            true,
                        ),
                        Some(Kind::Toolpath) => (
                            tr("templates-add-toolpath"),
                            match &setup_name {
                                Some(s) => tr_args("templates-add-toolpath-help", &[("setup", s)]),
                                None => tr("templates-no-setup"),
                            },
                            setup_name.is_some(),
                        ),
                        None => (tr("templates-add-toolpath"), String::new(), false),
                    };
                    if ui
                        .add_enabled(ok && !busy, egui::Button::new(label))
                        .on_hover_text(help)
                        .clicked()
                    {
                        apply = Some(i);
                    }
                    if r.kind == Some(Kind::Toolpath) && setup_name.is_none() {
                        ui.label(RichText::new(tr("templates-no-setup")).color(c(brand::AMBER)));
                    }
                });
            });
        });
    let w = &mut state.templates;
    if let Some(k) = pick {
        w.selected = Some(k);
    }
    if let Some(i) = apply
        && let Some(r) = rows.get(i)
    {
        let setup = (r.kind == Some(Kind::Toolpath))
            .then(|| w.setup.clone())
            .flatten();
        jobs.apply_template(&r.reference, setup.as_deref(), &r.name);
        w.close();
    }
    if !keep_open {
        w.close();
    }
}

fn show_save(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(form) = state.templates.save.clone() else {
        // Closed before the answer came; the status bar has it.
        jobs.template = None;
        return;
    };
    let Some(snap) = jobs.snapshot.clone() else {
        state.templates.save = None;
        return;
    };
    let dir = snap
        .path
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_default();
    let user = jobs.user_dir.is_some();
    let mut form = form;
    // The worker writes it, so that it holds the edits that waited (#154).
    match jobs.template.take() {
        Some(Ok(m)) => {
            let shown = match form.to {
                Destination::Project => m
                    .file
                    .strip_prefix(&dir)
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_else(|_| m.file.display().to_string()),
                Destination::User => m.file.display().to_string(),
            };
            state.templates.note = None;
            form.done = Some(tr_args(
                "templates-saved",
                &[("name", form.name.trim()), ("id", &m.id), ("file", &shown)],
            ));
            if let (Some(done), Some(s)) = (&mut form.done, &jobs.snapshot) {
                let untied = crate::vm::templates::untied_text(&s.project, &form.from);
                done.extend(untied.iter().flat_map(|t| [" ", t]));
            }
            state.templates.saved = Some(m.file);
        }
        Some(Err(why)) => {
            state.templates.note =
                Some((true, tr_args("templates-save-failed", &[("reason", &why)])));
        }
        None => {}
    }
    // The answer is about what the form had when Save was clicked.
    let saving = (jobs.running.as_ref()).is_some_and(|r| r.kind == JobKind::SaveTemplate);
    let mut keep_open = true;
    let (mut do_save, mut cancel) = (false, false);
    egui::Window::new(tr("templates-save-title"))
        .id(egui::Id::new("templates_save_window"))
        .open(&mut keep_open)
        .collapsible(false)
        .resizable(false)
        .default_width(460.0)
        .default_pos(ctx.content_rect().center() - egui::vec2(230.0, 120.0))
        .show(ctx, |ui| {
            if let Some(done) = &form.done {
                ui.label(RichText::new(done).color(c(brand::GREEN)));
                if ui.button(tr("templates-close")).clicked() {
                    cancel = true;
                }
                return;
            }
            let what = form.from.name_in(&snap.project).unwrap_or_default();
            ui.label(tr_args(
                match form.from {
                    From::Setup(_) => "templates-save-what-setup",
                    From::Toolpath(_) => "templates-save-what-toolpath",
                },
                &[("name", &what)],
            ));
            ui.add_space(6.0);
            if saving {
                ui.disable();
            }
            ui.horizontal(|ui| {
                let named = ui.label(tr("templates-name")).id;
                ui.add(egui::TextEdit::singleline(&mut form.name).desired_width(260.0))
                    .labelled_by(named);
            });
            ui.add_space(4.0);
            ui.label(tr("templates-where"));
            for to in destinations() {
                let enabled = to == Destination::Project || user;
                let label = tr(match to {
                    Destination::Project => "templates-to-project",
                    Destination::User => "templates-to-user",
                });
                let r = ui.add_enabled(enabled, egui::RadioButton::new(form.to == to, label));
                let r = if enabled || to == Destination::Project {
                    r
                } else {
                    r.on_disabled_hover_text(tr("templates-no-user"))
                };
                if r.clicked() {
                    form.to = to;
                }
            }
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let ok = !form.name.trim().is_empty() && !jobs.is_busy();
                if ui
                    .add_enabled(ok, egui::Button::new(tr("templates-save")))
                    .clicked()
                {
                    do_save = true;
                }
                if ui.button(tr("templates-cancel")).clicked() {
                    cancel = true;
                }
            });
            if let Some((err, text)) = &state.templates.note {
                let colour = if *err { brand::RED } else { brand::GREEN };
                ui.label(RichText::new(text).color(c(colour)));
            }
        });
    state.templates.save = Some(form.clone());
    if do_save {
        jobs.save_template(form.from, &form.name, form.to);
    }
    if cancel || !keep_open {
        state.templates.save = None;
        state.templates.note = None;
    }
}

/// The ribbon command **New from template**.
pub fn open_list(state: &mut UiState, setup: Option<String>) {
    state.templates.show(setup);
}

/// The ribbon command **Save as template**, for the selected Setup or
/// toolpath.
pub fn open_save(jobs: &Jobs, state: &mut UiState, selection: &Selection) {
    let from = match selection {
        Selection::Setup(id) => From::Setup(id.clone()),
        Selection::Toolpath(id) => From::Toolpath(id.clone()),
        _ => return,
    };
    if let Some(s) = &jobs.snapshot {
        state.templates.start_save(from, &s.project);
    }
}
