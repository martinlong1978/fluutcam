// SPDX-License-Identifier: MIT OR Apache-2.0

//! V inlays in the panels (#147): the inspector, the window that says what
//! one is made of, and the question before a half goes.

use super::UiState;
use super::draw::taken_ids;
use super::inspector::{
    Columns, GRID_SPACING, Reply, commit, diag, row, section, title, tool_picker,
};
use crate::brand::{Palette, c};
use crate::dialogs::Dialogs;
use crate::jobs::{Edit, Jobs};
use crate::text::{data, tr, tr_args};
use crate::vm::Selection;
use crate::vm::inlay::{MakeVm, entry};
use crate::vm::inspector::{DEPTHS, InlayRow, InlayVm};
use crate::vm::ribbon::Command;
use crate::vm::setup::GroupVm;
use eframe::egui::{self, Key, Modifiers, Vec2};
use fluut_core::ops::PlugSheet;
use fluut_model::edit::{Edit as ModelEdit, InlayEdit};
use fluut_model::project::Half;

/// The state of these windows.
#[derive(Clone, Debug, Default)]
pub struct InlayUi {
    make: Option<Making>,
    remove: Option<Removing>,
    /// **Show fit**.
    pub(super) fit: Option<super::fit::FitWindow>,
}

impl InlayUi {
    /// A question waits for its answer.
    pub fn asks(&self) -> bool {
        self.remove.is_some()
    }
}

/// The window **V inlay**. It follows the selection, so what it misses can be
/// selected while it is open.
#[derive(Clone, PartialEq, Debug)]
struct Making {
    /// What `vm` was made from.
    of: (u64, Selection),
    vm: MakeVm,
    /// The Sheet of the plugs that is chosen; `None` for a new one.
    on: Option<String>,
}

/// The question before a half goes.
#[derive(Clone, PartialEq, Debug)]
struct Removing {
    inlay: String,
    half: Half,
    title: String,
    /// The half is on a Sheet, so it can be taken off it alone.
    on_sheet: bool,
}

/// **V inlay**: makes it at once where nothing is missing and there is one
/// other Sheet, else opens the window.
pub(super) fn add(jobs: &mut Jobs, state: &mut UiState, sheet: &str) {
    let Some(s) = jobs.snapshot.clone() else {
        return;
    };
    let vm = MakeVm::new(&s, &state.selection, sheet);
    if let Some(on) = vm.only_sheet() {
        return make(jobs, state, &vm, on);
    }
    let on = vm.others.first().map(|(id, _)| id.clone());
    let of = (s.revision, state.selection.clone());
    state.inlay.make = Some(Making { of, vm, on });
}

fn make(jobs: &mut Jobs, state: &mut UiState, vm: &MakeVm, plugs: PlugSheet) {
    state.select_new = jobs.snapshot.as_ref().map(|s| taken_ids(s));
    jobs.edit(Edit::MakeInlays {
        sheet: vm.sheet.clone(),
        artworks: vm.artworks.clone(),
        plugs,
    });
}

/// Copies both halves of `inlay`.
pub(super) fn copy(jobs: &mut Jobs, state: &mut UiState, inlay: &str) {
    let Some(s) = jobs.snapshot.clone() else {
        return;
    };
    let Some(i) = s.project.inlay(inlay) else {
        return;
    };
    state.select_new = Some(taken_ids(&s));
    jobs.edit(Edit::CopyInlay {
        inlay: inlay.to_owned(),
        name: tr_args("name-copy", &[("name", i.title())]),
    });
}

/// Asks what goes with the half `item`.
pub(super) fn delete(jobs: &Jobs, state: &mut UiState, item: &Selection) {
    let (Some(s), Selection::Half { inlay, half }) = (&jobs.snapshot, item) else {
        return;
    };
    let Some(i) = s.project.inlay(inlay) else {
        return;
    };
    state.inlay.remove = Some(Removing {
        inlay: inlay.clone(),
        half: *half,
        title: tr_args("inlay-remove-title", &[("name", &data(i.title()))]),
        on_sheet: i.half(*half).setup.is_some(),
    });
}

pub(super) fn show(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    super::fit::show(ctx, jobs, state);
    make_window(ctx, jobs, state);
    remove_prompt(ctx, jobs, state);
}

fn key(ctx: &egui::Context, k: Key) -> bool {
    ctx.input_mut(|i| i.consume_key(Modifiers::NONE, k))
}

fn make_window(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(mut m) = state.inlay.make.take() else {
        return;
    };
    let Some(s) = jobs.snapshot.clone() else {
        return;
    };
    let vm = super::ribbon::vm_for(jobs, state, &state.selection);
    let of = (s.revision, state.selection.clone());
    if m.of != of {
        let sheet = vm.setup.as_deref().unwrap_or(&m.vm.sheet);
        m.vm = MakeVm::new(&s, &state.selection, sheet);
        m.of = of;
        let there = |id: &String| m.vm.others.iter().any(|(o, _)| o == id);
        if !m.on.as_ref().is_some_and(there) {
            m.on = m.vm.others.first().map(|(id, _)| id.clone());
        }
    }
    let (mut open, mut done, mut cancel) = (true, false, false);
    egui::Window::new(tr("ribbon-v-inlay"))
        .id(egui::Id::new("make_inlay"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .default_width(380.0)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            for text in &m.vm.problems {
                ui.label(format!("• {text}"));
            }
            if m.vm.problems.is_empty() {
                ui.label(tr_args("inlay-make-of", &[("names", &m.vm.names)]));
            }
            ui.label(tr("inlay-make-plug-on"));
            for (id, name) in &m.vm.others {
                let on = m.on.as_ref() == Some(id);
                if ui.radio(on, name).clicked() {
                    m.on = Some(id.clone());
                }
            }
            if ui.radio(m.on.is_none(), tr("inlay-new-sheet")).clicked() {
                m.on = None;
            }
            ui.horizontal(|ui| {
                let button = egui::Button::new(tr("inlay-make"));
                done = ui.add_enabled(m.vm.problems.is_empty(), button).clicked();
                cancel = ui.button(tr("inlay-make-cancel")).clicked();
            });
        });
    if done {
        let new = PlugSheet::New(m.vm.new_sheet.clone());
        let on = m.on.clone().map_or(new, PlugSheet::On);
        return make(jobs, state, &m.vm, on);
    }
    let free = !ctx.egui_wants_keyboard_input() && !state.inlay.asks();
    if open && !cancel && !(free && key(ctx, Key::Escape)) {
        state.inlay.make = Some(m);
    }
}

/// The question of [`delete`]: Enter deletes both halves, Esc keeps them.
fn remove_prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    enum Answer {
        Both,
        One,
        Keep,
    }
    let Some(r) = state.inlay.remove.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(&r.title)
        .id(egui::Id::new("remove_inlay"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(tr("inlay-remove-both-text"));
            if r.on_sheet {
                ui.label(tr("inlay-remove-one-text"));
            }
            ui.horizontal(|ui| {
                if ui.button(tr("inlay-remove-both")).clicked() {
                    answer = Some(Answer::Both);
                }
                let one = tr(match r.half {
                    Half::Pocket => "inlay-remove-pocket",
                    Half::Plug => "inlay-remove-plug",
                });
                if r.on_sheet && ui.button(one).clicked() {
                    answer = Some(Answer::One);
                }
                if ui.button(tr("artwork-delete-no")).clicked() {
                    answer = Some(Answer::Keep);
                }
            });
        });
    if answer.is_none() && key(ctx, Key::Escape) {
        answer = Some(Answer::Keep);
    }
    if answer.is_none() && key(ctx, Key::Enter) {
        answer = Some(Answer::Both);
    }
    let edit = match answer {
        None => return,
        Some(Answer::Keep) => None,
        Some(Answer::Both) => Some(InlayEdit::Remove(r.inlay)),
        Some(Answer::One) => Some(InlayEdit::set_half(&r.inlay, r.half, "setup", None)),
    };
    state.inlay.remove = None;
    if let Some(e) = edit {
        jobs.edit(Edit::Model(ModelEdit::Inlay(e)));
    }
}

/// The inspector of an inlay, the same from both halves.
pub(super) fn inspector(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    i: &InlayVm,
    p: &Palette,
) {
    let (jobs, state, dialogs) = run_with;
    title(ui, &i.title, (jobs, state, dialogs));
    ui.label(egui::RichText::new(&i.subtitle).color(c(p.weak_text)));
    let row = state.selection.row_id();
    if row.is_some_and(|id| !state.display.draws_row(&id)) {
        ui.label(egui::RichText::new(tr("toolpath-hidden")).color(c(p.weak_text)));
    }
    let selection = state.selection.clone();
    let vm = super::ribbon::vm_for(jobs, state, &selection);
    let commands = [Command::OtherHalf, Command::ShowFit];
    super::ribbon::command_row(ui, &vm, &commands, (jobs, state, dialogs));
    for d in &i.general {
        diag(ui, d);
    }
    ui.separator();
    // One place in the list for both halves: they have the same rows.
    let scroll = egui::ScrollArea::vertical().id_salt(("inlay", &i.inlay));
    scroll.show(ui, |ui| {
        let plain = |rows: &[InlayRow]| GroupVm {
            id: "",
            label: String::new(),
            rows: rows.iter().map(|r| r.row.clone()).collect(),
        };
        let mut all: Vec<GroupVm> = i.groups.iter().map(|g| plain(&g.rows)).collect();
        all.push(plain(&i.values));
        let cols = Columns::of(ui, &all, &[]);
        for g in &i.groups {
            section(ui, &g.label, p);
            ui.add_space(4.0);
            rows(ui, jobs, state, (&i.inlay, g.id), &g.rows, p, cols);
            ui.add_space(10.0);
            if g.id == DEPTHS {
                section(ui, &tr("inlay-tools"), p);
                ui.add_space(4.0);
                tools(ui, (jobs, state, dialogs), i, p, cols);
                ui.add_space(10.0);
            }
        }
    });
}

/// The V tool with its values, and the tools that clear the floors.
fn tools(
    ui: &mut egui::Ui,
    run_with: (&mut Jobs, &mut UiState, &mut Dialogs),
    i: &InlayVm,
    p: &Palette,
    cols: Columns,
) {
    let (jobs, state, dialogs) = run_with;
    let chosen = ui
        .horizontal(|ui| {
            let label = ui.label(tr("inspector-v-tool"));
            super::help::mark(ui, ("tool", &i.inlay), &i.tool.help);
            tool_picker(ui, ("tool", &i.inlay), &i.tool, label.id)
        })
        .inner;
    if let (Some(t), Some(s)) = (chosen, jobs.snapshot.clone()) {
        let e = entry(&s, &i.inlay, "tool", &t);
        commit(ui, jobs, state, "", e);
    }
    for d in &i.tool.diagnostics {
        diag(ui, d);
    }
    rows(ui, jobs, state, (&i.inlay, "values"), &i.values, p, cols);
    ui.add_space(6.0);
    if let Some(l) = &i.clearing {
        super::tools::show(ui, (jobs, state, dialogs), &i.inlay, l, p);
    } else {
        ui.label(egui::RichText::new(tr("inlay-no-clearing")).color(c(p.weak_text)));
        let selection = state.selection.clone();
        let vm = super::ribbon::vm_for(jobs, state, &selection);
        super::ribbon::command_row(ui, &vm, &[Command::AddTool], (jobs, state, dialogs));
    }
}

/// A grid of rows, each with its default and its messages under it.
fn rows(
    ui: &mut egui::Ui,
    jobs: &mut Jobs,
    state: &mut UiState,
    (inlay, group): (&str, &str),
    rows: &[InlayRow],
    p: &Palette,
    cols: Columns,
) {
    let grid = egui::Grid::new(("inlay", inlay, group))
        .num_columns(2)
        .spacing(GRID_SPACING)
        .min_col_width(cols.label);
    grid.show(ui, |ui| {
        for r in rows {
            let path = format!("inlay/{inlay}/{}", r.row.key);
            let mut typed = match row(ui, state, (&path, None), &r.row, p, cols) {
                Some(Reply::Text(text)) => Some(text),
                _ => None,
            };
            if r.set || r.note.is_some() || !r.diagnostics.is_empty() {
                ui.label("");
                ui.vertical(|ui| {
                    if let Some(note) = &r.note {
                        let text = egui::RichText::new(note).small();
                        ui.add(egui::Label::new(text.color(c(p.weak_text))).wrap());
                    }
                    if r.set {
                        let text = egui::RichText::new(tr("inspector-reset")).small();
                        if ui.add(egui::Button::new(text).frame(false)).clicked() {
                            state.entries.remove(&path);
                            typed = Some(String::new());
                        }
                    }
                    for d in &r.diagnostics {
                        diag(ui, d);
                    }
                });
                ui.end_row();
            }
            if let (Some(text), Some(s)) = (typed, jobs.snapshot.clone()) {
                let e = entry(&s, inlay, &r.row.key, &text);
                commit(ui, jobs, state, &path, e);
            }
        }
    });
}
