// SPDX-License-Identifier: MIT OR Apache-2.0

//! What happens with the answer of a file dialog, and the "unsaved
//! changes" question that a project-replacing answer can raise. The ribbon
//! asks the dialog (`ui::ribbon`); the frame passes the path here.

use super::UiState;
use crate::dialogs::{DialogKind, Dialogs, Picked};
use crate::jobs::{JobKind, Jobs, LockChoice, Outcome, PostRequest, Recovery};
use crate::text::{tr, tr_args};
use crate::vm::unsaved::{Choice, Guard, Next, Saved, Seen, Step};
use eframe::egui;
use fluut_model::project::DisplayUnit;
use std::path::PathBuf;

/// The folder of the open project's file.
fn dir_of(jobs: &Jobs) -> Option<PathBuf> {
    jobs.snapshot
        .as_ref()
        .and_then(|s| s.path.parent().map(PathBuf::from))
}

/// The posts Post offers: the open project's (built-in and its own), else
/// the built-in ones.
pub fn post_choices(jobs: &Jobs) -> Vec<crate::posts::PostChoice> {
    jobs.snapshot
        .as_ref()
        .map_or_else(|| crate::posts::choices().to_vec(), |s| s.posts.clone())
}

/// The extension of the files post `id` writes.
fn post_extension(jobs: &Jobs, id: &str) -> String {
    crate::posts::extension_in(&post_choices(jobs), id)
}

/// The name a save dialog offers for `kind`.
fn name_for(jobs: &Jobs, state: &UiState, kind: DialogKind) -> String {
    let project = || {
        jobs.snapshot
            .as_ref()
            .map_or_else(|| "project.fluut".to_owned(), |s| s.file_name())
    };
    match kind {
        DialogKind::PostOutput => {
            let stem = jobs
                .snapshot
                .as_ref()
                .and_then(|s| s.path.file_stem().map(|n| n.to_string_lossy().into_owned()));
            let ext = post_extension(jobs, &state.post_id);
            format!("{}.{ext}", stem.unwrap_or_else(|| "output".to_owned()))
        }
        _ => project(),
    }
}

/// Opens the dialog of `kind`, in the project's folder.
pub fn ask(jobs: &Jobs, state: &UiState, dialogs: &mut Dialogs, kind: DialogKind) {
    let name = name_for(jobs, state, kind);
    dialogs.request(kind, dir_of(jobs), &name);
}

/// The project's machine on the title bar, beside the unit badge (#95):
/// a list of the machines the project can be on, with no "None". Returns
/// the machine chosen. The title bar lays out right to left, so the list
/// comes first and its label lands to its left.
pub(super) fn machine_choice(
    ui: &mut egui::Ui,
    current: &str,
    machines: &[fluut_core::ops::MachineChoice],
) -> Option<String> {
    let mut chosen = current.to_owned();
    let name = machines
        .iter()
        .find(|m| m.reference == current)
        .map_or_else(|| current.to_owned(), |m| m.name.clone());
    let list = egui::ComboBox::from_id_salt("project-machine")
        .selected_text(name)
        .width(200.0)
        .show_ui(ui, |ui| {
            for m in machines {
                ui.selectable_value(&mut chosen, m.reference.clone(), &m.name);
            }
        })
        .response;
    let label = ui.label(tr("title-machine"));
    list.labelled_by(label.id)
        .on_hover_text(tr("title-machine-help"));
    (chosen != current).then_some(chosen)
}

/// A new project the native dialog has a file for, waiting for its unit
/// and its machine (#95).
#[derive(Clone, Debug)]
pub struct NewProject {
    pub path: PathBuf,
    /// The unit offered first.
    pub first: DisplayUnit,
    /// The machines it can be on: built-in, and those beside the file.
    pub machines: Vec<fluut_core::ops::MachineChoice>,
    /// The machine chosen, `id@major`: the generic 3-axis router at first.
    pub machine: String,
}

impl NewProject {
    pub fn new(path: PathBuf, first: DisplayUnit) -> NewProject {
        let machines = fluut_core::Session::new_project_machines(&path);
        let default = fluut_core::ops::MACHINE_THREE_AXIS;
        let machine = if machines.iter().any(|m| m.reference == default) {
            default.to_owned()
        } else {
            machines
                .first()
                .map_or_else(|| default.to_owned(), |m| m.reference.clone())
        };
        NewProject {
            path,
            first,
            machines,
            machine,
        }
    }
}

/// The unit and machine of a new project: the native dialog cannot ask, so
/// a small window does, after it. The unit asked for comes first; the
/// machine list starts at the generic 3-axis router (#95).
pub fn units_prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState) {
    let Some(n) = state.new_project.as_mut() else {
        return;
    };
    let (path, first) = (n.path.clone(), n.first);
    let units = if first == DisplayUnit::Inch {
        [DisplayUnit::Inch, DisplayUnit::Mm]
    } else {
        [DisplayUnit::Mm, DisplayUnit::Inch]
    };
    let mut answer = None;
    let mut cancelled = false;
    egui::Window::new(tr("units-title"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let label = ui.label(tr("units-machine"));
                let name = n
                    .machines
                    .iter()
                    .find(|m| m.reference == n.machine)
                    .map_or_else(|| n.machine.clone(), |m| m.name.clone());
                egui::ComboBox::from_id_salt("new-project-machine")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        for m in &n.machines {
                            ui.selectable_value(&mut n.machine, m.reference.clone(), &m.name);
                        }
                    })
                    .response
                    .labelled_by(label.id)
                    .on_hover_text(tr("units-machine-help"));
            });
            ui.label(tr("units-text"));
            ui.horizontal(|ui| {
                for u in units {
                    let id = match u {
                        DisplayUnit::Mm => "units-mm",
                        DisplayUnit::Inch => "units-inch",
                    };
                    if ui.button(tr(id)).clicked() {
                        answer = Some(u);
                    }
                }
                cancelled = ui.button(tr("units-cancel")).clicked();
            });
        });
    let machine = n.machine.clone();
    if cancelled {
        state.new_project = None;
    } else if let Some(u) = answer {
        state.new_project = None;
        request(ctx, jobs, state, Next::New(path, u, machine));
    }
}

fn is_dirty(jobs: &Jobs) -> bool {
    jobs.snapshot.as_ref().is_some_and(|s| s.dirty)
}

/// Does `next`, asking first when that would throw away unsaved changes.
pub fn request(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, next: Next) {
    if is_dirty(jobs) {
        state.pending = Some(Guard::new(next));
    } else {
        run(ctx, jobs, state, next);
    }
}

fn run(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, next: Next) {
    match next {
        Next::Open(path) => jobs.open(path),
        Next::New(path, units, machine) => jobs.new_project(path, units, &machine),
        Next::Close => {
            // The next close request is the one sent here: let it through.
            state.closing = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

/// A close request of the window (its button, Alt+F4, a quit from the OS)
/// with unsaved changes is cancelled and asked about instead.
pub fn intercept_close(ctx: &egui::Context, jobs: &Jobs, state: &mut UiState) {
    if !ctx.input(|i| i.viewport().close_requested()) {
        return;
    }
    if state.closing || !is_dirty(jobs) {
        // The window closes: what the journal holds is saved, or the user
        // chose to leave it, so the next start has nothing to recover. A
        // read-only window has no journal: the one there is the owner's.
        if let Some(s) = jobs.snapshot.as_ref().filter(|s| !s.read_only) {
            let _ = fluut_core::Session::discard_recovery(&s.path);
        }
        return;
    }
    ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
    if state.pending.is_none() {
        state.pending = Some(Guard::new(Next::Close));
    }
}

/// The question after a crash: Recover, Discard or Not now. Keys: R, D, N
/// and Esc. Asked when a project to open has unsaved changes in its
/// journal; nothing is opened until the answer, and Not now leaves the
/// journal where it is.
pub fn recovery_prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &UiState) {
    // The unsaved-changes question of the project that is open comes first,
    // and the crash report dialog of a restart after a crash.
    if state.pending.is_some() || state.crash.shown().is_some() {
        return;
    }
    let Some(offer) = jobs.recovery.clone() else {
        return;
    };
    let name = offer
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut answer = None;
    egui::Modal::new(egui::Id::new("RecoveryModal")).show(ctx, |ui| {
        ui.heading(tr("recover-title"));
        ui.label(tr_args(
            "recover-text",
            &[("name", &name), ("count", &offer.changes.to_string())],
        ));
        ui.label(tr("recover-note"));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let recover = ui.button(tr("recover-recover"));
            if ctx.memory(|m| m.focused().is_none()) {
                recover.request_focus();
            }
            if recover.clicked() {
                answer = Some(Recovery::Recover);
            }
            if ui.button(tr("recover-discard")).clicked() {
                answer = Some(Recovery::Discard);
            }
            if ui.button(tr("recover-cancel")).clicked() {
                jobs.recovery = None;
            }
        });
        ui.weak(tr("recover-keys"));
    });
    let none = egui::Modifiers::NONE;
    let key = |k| ctx.input_mut(|i| i.consume_key(none, k));
    if key(egui::Key::Escape) || key(egui::Key::N) {
        jobs.recovery = None;
    } else if key(egui::Key::R) {
        answer = Some(Recovery::Recover);
    } else if key(egui::Key::D) {
        answer = Some(Recovery::Discard);
    }
    if let Some(r) = answer {
        jobs.open_locked(offer.path, r, offer.lock);
    }
}

/// The question when another FluutCAM has the project open (spec 01
/// §1.9): Open read-only or Cancel, and Take over when the lock cannot be
/// checked. Keys: O, T, C and Esc. Nothing is opened until the answer.
pub fn lock_prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &UiState) {
    // After the unsaved-changes question and the crash report dialog, as
    // the recovery question; an open offers one of the two, never both.
    if state.pending.is_some() || state.crash.shown().is_some() {
        return;
    }
    let Some(offer) = jobs.locked.clone() else {
        return;
    };
    let name = offer
        .path
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let o = &offer.owner;
    let mut answer = None;
    egui::Modal::new(egui::Id::new("LockModal")).show(ctx, |ui| {
        ui.heading(tr("lock-title"));
        ui.label(tr_args(
            "lock-text",
            &[
                ("name", &name),
                ("user", &o.user),
                ("host", &o.host),
                ("pid", &o.pid.to_string()),
                ("since", &o.since_text()),
            ],
        ));
        ui.label(tr("lock-note"));
        if offer.can_take_over {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                tr_args("lock-unknown", &[("host", &o.host)]),
            );
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let read_only = ui.button(tr("lock-read-only"));
            if ctx.memory(|m| m.focused().is_none()) {
                read_only.request_focus();
            }
            if read_only.clicked() {
                answer = Some(LockChoice::ReadOnly);
            }
            if offer.can_take_over && ui.button(tr("lock-take-over")).clicked() {
                answer = Some(LockChoice::TakeOver);
            }
            if ui.button(tr("lock-cancel")).clicked() {
                jobs.locked = None;
            }
        });
        ui.weak(tr(if offer.can_take_over {
            "lock-keys-take-over"
        } else {
            "lock-keys"
        }));
    });
    let none = egui::Modifiers::NONE;
    let key = |k| ctx.input_mut(|i| i.consume_key(none, k));
    if key(egui::Key::Escape) || key(egui::Key::C) {
        jobs.locked = None;
    } else if key(egui::Key::O) {
        answer = Some(LockChoice::ReadOnly);
    } else if offer.can_take_over && key(egui::Key::T) {
        answer = Some(LockChoice::TakeOver);
    }
    if let Some(l) = answer {
        jobs.open_locked(offer.path, Recovery::Ask, l);
    }
}

/// Whether the open project has a file that Save may write: not when it
/// has none yet, or is open read-only (another FluutCAM has that file).
pub fn has_own_file(jobs: &Jobs) -> bool {
    jobs.snapshot
        .as_ref()
        .is_some_and(|s| !s.read_only && s.path.is_file())
}

/// How the last job ended, for the guard.
fn saved(jobs: &Jobs) -> Saved {
    match &jobs.last {
        Some((JobKind::Save, Outcome::Saved { .. })) => Saved::Yes,
        Some((JobKind::Save, Outcome::Failed(_) | Outcome::Cancelled)) => Saved::Failed,
        _ => Saved::Other,
    }
}

/// Work that closing the window would stop.
fn stops_work(jobs: &Jobs) -> Option<JobKind> {
    jobs.running
        .as_ref()
        .map(|r| r.kind)
        .filter(|k| matches!(k, JobKind::Calculate | JobKind::Simulate | JobKind::Post))
}

/// The question: Save, Don't save or Cancel. Keys: S, D, C and Esc; Enter
/// presses the focused button, which is Save at first.
fn ask_window(ctx: &egui::Context, jobs: &Jobs, next: &Next) -> Option<Choice> {
    let name = jobs
        .snapshot
        .as_ref()
        .map_or_else(String::new, |s| s.file_name());
    let mut answer = None;
    egui::Modal::new(egui::Id::new("UnsavedChangesModal")).show(ctx, |ui| {
        ui.heading(tr("unsaved-title"));
        ui.label(tr_args("unsaved-text", &[("name", &name)]));
        if matches!(next, Next::Close)
            && let Some(kind) = stops_work(jobs)
        {
            let id = if kind == JobKind::Simulate {
                "unsaved-running-simulation"
            } else {
                "unsaved-running"
            };
            ui.colored_label(ui.visuals().warn_fg_color, tr(id));
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let save = ui.button(tr("unsaved-save"));
            if ctx.memory(|m| m.focused().is_none()) {
                save.request_focus();
            }
            if save.clicked() {
                answer = Some(Choice::Save);
            }
            if ui.button(tr("unsaved-discard")).clicked() {
                answer = Some(Choice::Discard);
            }
            if ui.button(tr("unsaved-cancel")).clicked() {
                answer = Some(Choice::Cancel);
            }
        });
        ui.weak(tr("unsaved-keys"));
    });
    let none = egui::Modifiers::NONE;
    let key = |k| ctx.input_mut(|i| i.consume_key(none, k));
    if key(egui::Key::Escape) || key(egui::Key::C) {
        answer = Some(Choice::Cancel);
    } else if key(egui::Key::S) {
        answer = Some(Choice::Save);
    } else if key(egui::Key::D) {
        answer = Some(Choice::Discard);
    }
    answer
}

/// The unsaved-changes question, and what follows the answer: the save, a
/// Save as dialog for a project without a file, and then the action.
pub fn unsaved_prompt(
    ctx: &egui::Context,
    jobs: &mut Jobs,
    state: &mut UiState,
    dialogs: &mut Dialogs,
) {
    let Some(mut guard) = state.pending.take() else {
        return;
    };
    let mut step = Step::Wait;
    if guard.is_asking()
        && let Some(c) = ask_window(ctx, jobs, &guard.next)
    {
        step = guard.choose(c, has_own_file(jobs));
    }
    if step == Step::Wait {
        step = guard.poll(Seen {
            busy: jobs.is_busy(),
            finished: jobs.finished,
            last: saved(jobs),
            dialog_open: dialogs.is_open(),
        });
    }
    match step {
        Step::Wait => {}
        Step::Save => jobs.save(),
        Step::AskPath => ask(jobs, state, dialogs, DialogKind::SaveAs),
        Step::SaveAs(p) => jobs.save_as(p),
        Step::Run(next) => {
            run(ctx, jobs, state, next);
            return;
        }
        Step::Stop => return,
    }
    state.pending = Some(guard);
}

/// Acts on a path the user chose in a dialog. Replacing a project with
/// unsaved changes asks first.
pub fn picked(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, p: Picked) {
    use DialogKind as K;
    let replace = match p.kind {
        K::Open => Some(Next::Open(p.path.clone())),
        _ => None,
    };
    match (p.kind, replace) {
        (K::New(u), _) => state.new_project = Some(NewProject::new(p.path, u)),
        (_, Some(r)) => request(ctx, jobs, state, r),
        // The Save as of a Save that the question asked for.
        (K::SaveAs, None) if state.pending.as_ref().is_some_and(Guard::awaits_path) => {
            if let Some(g) = state.pending.as_mut() {
                g.path_picked(p.path);
            }
        }
        (K::SaveAs, None) => jobs.save_as(p.path),
        (K::Import, None) if super::linked::is_linked_file(&p.path) => jobs.read_link(p.path),
        (K::Import, None) => jobs.import_model(p.path),
        (K::PostOutput, None) => {
            let mut output = p.path;
            if output.extension().is_none() {
                output.set_extension(post_extension(jobs, &state.post_id));
            }
            let (date, time) = (state.clock)();
            jobs.post(PostRequest {
                post: state.post_id.clone(),
                output,
                date,
                time,
            });
        }
        _ => {}
    }
}
