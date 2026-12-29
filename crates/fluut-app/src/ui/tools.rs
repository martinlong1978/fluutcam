// SPDX-License-Identifier: MIT OR Apache-2.0

//! The list of tools of a toolpath in the inspector (#144), in the place of
//! the picker of its one tool, or under that of a V tool (#146): a picker, the state, the time and the values of
//! each tool, and buttons to move it and to take it out.

use super::browser::status_icon;
use super::inspector::{commit, diag, entry, entry_message, tool_picker};
use super::{UiState, help, icons};
use crate::brand::{Palette, c};
use crate::change;
use crate::dialogs::Dialogs;
use crate::jobs::Jobs;
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::inspector::{FieldVm, ToolEntryVm, ToolListVm, Widget};
use crate::vm::ribbon::Command;
use crate::vm::tool_list::{ToolAct, lost_feeds, owner, typed};
use crate::vm::tree::{RowStatus, calculating};
use eframe::egui::{self, Color32, CornerRadius, Stroke, Vec2};

/// Does `act` to the tools of toolpath `id`.
pub(super) fn act(jobs: &mut Jobs, state: &mut UiState, id: &str, act: ToolAct) {
    let Some(s) = jobs.snapshot.clone() else {
        return;
    };
    // Text being typed is for the place of a tool, which may be another now.
    if !matches!(act, ToolAct::Value { .. }) {
        let tp = owner(&s.project, id).map(|t| t.kind());
        if let Some(field) = tp.and_then(fluut_model::project::tool_list_field) {
            let list = format!("{id}/{field}");
            state.entries.retain(|k, _| !k.starts_with(&list));
        }
        state.entry_error = None;
    }
    // What a list has no place for is named once, when it is made.
    if matches!(act, ToolAct::Add | ToolAct::One) {
        let tp = s.project.toolpath(id).map(|(_, t)| t);
        let lost = tp.filter(|t| t.tool_list().is_none()).map(lost_feeds);
        state.tools_note = (lost.filter(|l| !l.is_empty())).map(|l| (id.to_owned(), l.join(", ")));
    }
    if let Some(e) = change::tools(&s, id, act) {
        jobs.edit(e);
    }
}

/// The list of toolpath `id`.
pub(super) fn show(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    id: &str,
    list: &ToolListVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(&list.summary).strong());
        help::mark(ui, ("tools", id), &list.help);
    });
    for d in &list.diagnostics {
        diag(ui, d);
    }
    if let Some((_, names)) = state.tools_note.as_ref().filter(|(of, _)| of == id) {
        let text = tr_args("tools-lost-feeds", &[("names", names)]);
        ui.add(egui::Label::new(egui::RichText::new(text).small()).wrap());
    }
    let running = calculating(jobs.running.as_ref()).map(|(id, pct)| (id.to_owned(), pct));
    let mut done = None;
    for (at, e) in list.entries.iter().enumerate() {
        ui.separator();
        let running = running.as_ref().map(|(id, pct)| (id.as_str(), *pct));
        done = heading(ui, at, e, running, p).or(done);
        ui.push_id((id, at), |ui| {
            egui::Grid::new("values")
                .num_columns(2)
                .spacing(super::inspector::GRID_SPACING)
                .min_col_width(110.0)
                .show(ui, |ui| {
                    for f in &e.values {
                        done = value(ui, jobs, state, (id, at), f, p).or(done.take());
                    }
                });
        });
    }
    ui.separator();
    let selection = match &state.selection {
        half @ Selection::Half { .. } => half.clone(),
        _ => Selection::Toolpath(id.to_owned()),
    };
    let vm = super::ribbon::vm_for(jobs, state, &selection);
    super::ribbon::command_row(ui, &vm, &[Command::AddTool], (jobs, state, dialogs));
    if let Some(a) = done {
        act(jobs, state, id, a);
    }
}

/// The name, the state, the time and the buttons of a tool, over its picker.
fn heading(
    ui: &mut egui::Ui,
    at: usize,
    e: &ToolEntryVm,
    running: Option<(&str, u8)>,
    p: &Palette,
) -> Option<ToolAct> {
    let mut done = None;
    let label = ui
        .horizontal(|ui| {
            if let Some(part) = &e.part {
                let status = match running {
                    Some((id, pct)) if id == part.id => RowStatus::Calculating(pct),
                    _ => part.status,
                };
                status_icon(ui, status, &status.text());
            }
            let label = ui.label(egui::RichText::new(&e.label).strong());
            if let Some(part) = &e.part {
                ui.label(
                    egui::RichText::new(&part.time)
                        .small()
                        .color(c(p.weak_text)),
                );
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let number = (at + 1).to_string();
                let name = |id: &str| tr_args(id, &[("number", &number)]);
                if button(ui, "delete", &name("tools-remove"), true, p) {
                    done = Some(ToolAct::Remove { at });
                }
                if button(ui, "move-down", &name("tools-down"), e.can_move_down, p) {
                    done = Some(ToolAct::Move { at, up: false });
                }
                if button(ui, "move-up", &name("tools-up"), e.can_move_up, p) {
                    done = Some(ToolAct::Move { at, up: true });
                }
            });
            label.id
        })
        .inner;
    if let Some(reference) = tool_picker(ui, ("tool", at), &e.tool, label) {
        done = Some(ToolAct::Use { at, reference });
    }
    for d in &e.tool.diagnostics {
        diag(ui, d);
    }
    done
}

/// A small button with the icon of a command.
fn button(ui: &mut egui::Ui, icon: &'static str, name: &str, enabled: bool, p: &Palette) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(22.0), sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name));
    if enabled && (r.hovered() || r.has_focus()) {
        let line = Stroke::new(1.0, c(crate::brand::CUTTER_ORANGE));
        let fill: Color32 = c(p.raised);
        (ui.painter()).rect(
            rect,
            CornerRadius::same(4),
            fill,
            line,
            egui::StrokeKind::Inside,
        );
    }
    icons::paint(ui, rect, icon, 16.0, enabled, p);
    r.on_hover_text(name).clicked()
}

/// A value of a tool: the box, with the preset of the tool under it.
fn value(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    (id, at): (&str, usize),
    f: &FieldVm,
    p: &Palette,
) -> Option<ToolAct> {
    let key = f.path.rsplit('.').next().unwrap_or_default();
    let path = format!("{id}/{}", f.path);
    let label = ui
        .horizontal(|ui| {
            let label = ui.label(&f.label);
            if let Some(text) = &f.help {
                help::mark(ui, (id, &f.path), text);
            }
            // The boxes of two tools have the same name on the screen.
            let number = (at + 1).to_string();
            let name = tr_args("tools-value", &[("name", &f.label), ("number", &number)]);
            (ui.ctx()).accesskit_node_builder(label.id, |n| n.set_value(name));
            label.id
        })
        .inner;
    let mut done = None;
    ui.vertical(|ui| {
        let unit = match &f.widget {
            Widget::Number { unit } => *unit,
            _ => None,
        };
        let help = tr("inspector-entry-help");
        let text = ui
            .horizontal(|ui| entry(ui, state, &path, &f.value, unit, label, &help))
            .inner;
        if let (Some(text), Some(s)) = (text, jobs.snapshot.clone()) {
            match typed(&s, id, at, key, &text) {
                Ok(a) => {
                    state.entry_error = None;
                    done = Some(a);
                }
                Err(why) => commit(ui, jobs, state, &path, Err(why)),
            }
        }
        if f.set {
            let text = egui::RichText::new(tr("inspector-reset")).small();
            if ui.add(egui::Button::new(text).frame(false)).clicked() {
                state.entries.remove(&path);
                done = (jobs.snapshot.as_ref()).and_then(|s| typed(s, id, at, key, "").ok());
            }
        } else {
            let text = egui::RichText::new(&f.default_text).small();
            ui.label(text.color(c(p.weak_text)));
        }
        entry_message(ui, state, &path);
        for d in &f.diagnostics {
            diag(ui, d);
        }
    });
    ui.end_row();
    done
}
