// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Post writes (#69). The program is made first, so the window knows
//! how many files it is: one file opens the system's Save dialog, several
//! its folder dialog. The files are named as `fluut post` names them, and
//! before any of them is replaced the window lists them all and asks. It also
//! asks about the files that an earlier, longer program left in the folder
//! (#182).
//!
//! Before all that it says what the user should know of a program that may
//! hit something: Setups with no good simulation, and the toolpaths'
//! warnings about fixtures and the travel (#174). It forbids nothing.

use super::UiState;
use crate::dialogs::{DialogKind, Dialogs, Picked};
use crate::jobs::{Jobs, PostRequest, Program};
use crate::text::{tr, tr_args};
use crate::vm::Selection;
use crate::vm::ribbon::Stage;
use eframe::egui;
use fluut_core::{SetupCheck, SimState, leftover_files, post_files};
use std::path::{Path, PathBuf};

/// A program waiting for its place.
#[derive(Clone, Debug)]
pub struct Posting {
    program: Program,
    step: Step,
}

#[derive(Clone, PartialEq, Debug)]
enum Step {
    /// The program may hit something: say so first.
    Check,
    /// Open the dialog once no other is showing.
    Ask,
    /// The dialog is open.
    Choosing,
    /// Files would be replaced, or an earlier program left some: ask.
    Confirm(Places),
    /// Write once the worker is free.
    Write(Places),
}

/// The files of a program, and those of an earlier one that come after them:
/// to ask about, and then those to delete.
#[derive(Clone, PartialEq, Debug)]
struct Places {
    files: Vec<PathBuf>,
    old: Vec<PathBuf>,
}

/// Post: makes the program with the project's post; [`prompt`] then asks
/// where it goes. The worker says which post that is: the window's copy of
/// the project may not have the last choice yet (#127).
pub fn start(jobs: &mut Jobs, state: &UiState) {
    let (date, time) = (state.clock)();
    jobs.post(PostRequest {
        post: None,
        output: None,
        date,
        time,
    });
}

/// The name of the program's first file: the project's, with the post's
/// extension.
fn first_name(jobs: &Jobs, program: &Program) -> String {
    let stem = jobs
        .snapshot
        .as_ref()
        .and_then(|s| s.path.file_stem().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "output".to_owned());
    format!("{stem}.{}", program.extension)
}

fn files_label(files: &[PathBuf]) -> Vec<String> {
    files
        .iter()
        .map(|f| {
            f.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        })
        .collect()
}

/// Acts on the file or folder chosen. `confirmed`: the dialog has asked
/// before it returned a file that exists.
pub fn picked(jobs: &mut Jobs, state: &mut UiState, p: Picked, confirmed: bool) {
    let Some(w) = state.posting.as_mut().filter(|w| w.step == Step::Choosing) else {
        return;
    };
    // Changed while the dialog was open: the program is out of date.
    if jobs
        .snapshot
        .as_ref()
        .is_none_or(|s| s.project != w.program.project)
    {
        state.posting = None;
        state.post_again = true;
        return;
    }
    let count = w.program.files.len();
    let (files, confirmed) = match p.kind {
        DialogKind::PostFolder { .. } => {
            let first = p.path.join(first_name(jobs, &w.program));
            (post_files(&first, count), false)
        }
        _ => {
            let mut first = p.path;
            let typed = first.extension().is_some();
            if !typed {
                first.set_extension(&w.program.extension);
            }
            (post_files(&first, count), confirmed && typed)
        }
    };
    let old = files
        .first()
        .map_or_else(Vec::new, |f| leftover_files(f, count));
    let ask = !old.is_empty() || (!confirmed && files.iter().any(|f| f.exists()));
    let places = Places { files, old };
    w.step = if ask {
        Step::Confirm(places)
    } else {
        Step::Write(places)
    };
}

/// The steps from a program to its files: the dialog, the question before
/// files are replaced, and the writing.
pub fn prompt(ctx: &egui::Context, jobs: &mut Jobs, state: &mut UiState, dialogs: &mut Dialogs) {
    state.post_again |= std::mem::take(&mut jobs.stale_program);
    if state.post_again && !jobs.is_busy() {
        state.post_again = false;
        start(jobs, state);
    }
    if let Some(program) = jobs.program.take() {
        let clear = program.unchecked.is_empty() && program.risks.is_empty();
        let step = if clear { Step::Ask } else { Step::Check };
        state.posting = Some(Posting { program, step });
    }
    let Some(mut w) = state.posting.take() else {
        return;
    };
    if w.step == Step::Check {
        match ask_check(ctx, &w.program) {
            Some(Checked::Post) => w.step = Step::Ask,
            Some(Checked::Cancel) => {
                jobs.post_cancelled();
                return;
            }
            Some(Checked::Show(to, run)) => {
                jobs.post_cancelled();
                if let Selection::Setup(id) = &to {
                    state.stage = Stage::Simulate;
                    if run {
                        jobs.simulate(id);
                    }
                }
                match to {
                    // It can be on one tool of a toolpath with several.
                    Selection::Toolpath(id) => state.select_toolpath(&id),
                    to => state.select(to),
                }
                return;
            }
            None => {}
        }
    }
    if let Step::Confirm(places) = &w.step {
        match ask_replace(ctx, places) {
            Some(Answer::Write { delete }) => {
                let mut places = places.clone();
                if !delete {
                    places.old.clear();
                }
                w.step = Step::Write(places);
            }
            Some(Answer::Elsewhere) => w.step = Step::Ask,
            Some(Answer::Cancel) => {
                jobs.post_cancelled();
                return;
            }
            None => {}
        }
    }
    match &w.step {
        Step::Ask if !dialogs.is_open() => {
            let kind = match w.program.files.len() {
                0 | 1 => DialogKind::PostOutput,
                files => DialogKind::PostFolder { files },
            };
            let dir = super::project::dir_of(jobs);
            dialogs.request(kind, dir, &first_name(jobs, &w.program));
            w.step = Step::Choosing;
        }
        // Closed with nothing chosen.
        Step::Choosing if !dialogs.is_open() => {
            jobs.post_cancelled();
            return;
        }
        Step::Write(p) if !jobs.is_busy() => {
            let Places { files, old } = p.clone();
            jobs.write_program(w.program, files, old);
            return;
        }
        _ => {}
    }
    state.posting = Some(w);
}

enum Checked {
    Post,
    Cancel,
    /// Go to a Setup in the Simulate stage, or to a toolpath; `true` starts
    /// the simulation of the Setup.
    Show(Selection, bool),
}

/// What the simulation says of a Setup, and the text of the button to it.
fn sim_line(c: &SetupCheck) -> (String, &'static str) {
    let text = |key| tr_args(key, &[("setup", &c.name)]);
    match c.state {
        SimState::Never => (text("post-check-never"), "post-check-simulate"),
        SimState::OutOfDate => (text("post-check-old"), "post-check-simulate"),
        SimState::Done { errors, .. } => (
            tr_args(
                "post-check-errors",
                &[("setup", &c.name), ("count", &errors.to_string())],
            ),
            "post-check-show",
        ),
    }
}

/// Setups that are not simulated, are out of date or have errors, and the
/// warnings about what the machine may hit, each with a button to it. Esc
/// cancels.
fn ask_check(ctx: &egui::Context, p: &Program) -> Option<Checked> {
    let mut answer = None;
    let row = |ui: &mut egui::Ui, id: usize, text: &str, button: &str| {
        ui.push_id(id, |ui| {
            ui.horizontal_top(|ui| {
                let go = ui.button(tr(button)).clicked();
                let text = egui::RichText::new(text).color(ui.visuals().warn_fg_color);
                ui.add(egui::Label::new(text).wrap());
                go
            })
            .inner
        })
        .inner
    };
    egui::Modal::new(egui::Id::new("CheckProgramModal")).show(ctx, |ui| {
        ui.set_max_width(560.0);
        ui.heading(tr("post-check-title"));
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                if !p.unchecked.is_empty() {
                    ui.label(tr("post-check-sims"));
                }
                for (i, c) in p.unchecked.iter().enumerate() {
                    let (text, button) = sim_line(c);
                    if row(ui, i, &text, button) {
                        let run = button == "post-check-simulate";
                        answer = Some(Checked::Show(Selection::Setup(c.setup.clone()), run));
                    }
                }
                if !p.risks.is_empty() {
                    ui.add_space(6.0);
                    ui.label(tr("post-check-risks"));
                }
                for (i, d) in p.risks.iter().enumerate() {
                    let place = d.place(&p.project);
                    let text = place.map_or_else(
                        || d.message.clone(),
                        |place| format!("{place}: {}", d.message),
                    );
                    if row(ui, p.unchecked.len() + i, &text, "post-check-show")
                        && let Some(t) = &d.toolpath
                    {
                        answer = Some(Checked::Show(Selection::Toolpath(t.clone()), false));
                    }
                }
            });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if ui.button(tr("post-check-post")).clicked() {
                answer = Some(Checked::Post);
            }
            let cancel = ui.button(tr("unsaved-cancel"));
            if ctx.memory(|m| m.focused().is_none()) {
                cancel.request_focus();
            }
            if cancel.clicked() {
                answer = Some(Checked::Cancel);
            }
        });
    });
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        answer = Some(Checked::Cancel);
    }
    answer
}

#[derive(Copy, Clone)]
enum Answer {
    /// `delete`: the files of the earlier program go.
    Write {
        delete: bool,
    },
    Elsewhere,
    Cancel,
}

/// Which files will be written, which of them are there already, and which
/// are left from an earlier program. Esc cancels; no key replaces or deletes.
fn ask_replace(ctx: &egui::Context, Places { files, old }: &Places) -> Option<Answer> {
    let mut answer = None;
    let folder = files
        .first()
        .and_then(|f| f.parent())
        .map_or_else(String::new, |d: &Path| d.display().to_string());
    egui::Modal::new(egui::Id::new("ReplaceProgramModal")).show(ctx, |ui| {
        ui.set_max_width(460.0);
        let replaces = files.iter().any(|f| f.exists());
        ui.heading(tr(if replaces {
            "post-replace-title"
        } else {
            "post-leftover-title"
        }));
        ui.label(tr_args("post-replace-text", &[("folder", &folder)]));
        egui::ScrollArea::vertical()
            .max_height(240.0)
            .show(ui, |ui| {
                for (f, name) in files.iter().zip(files_label(files)) {
                    if f.exists() {
                        let text = tr_args("post-replace-old", &[("name", &name)]);
                        ui.colored_label(ui.visuals().warn_fg_color, text);
                    } else {
                        ui.label(tr_args("post-replace-new", &[("name", &name)]));
                    }
                }
                if !old.is_empty() {
                    ui.add_space(6.0);
                    ui.label(tr("post-leftover-text"));
                    for name in files_label(old) {
                        let text = tr_args("post-leftover-file", &[("name", &name)]);
                        ui.colored_label(ui.visuals().warn_fg_color, text);
                    }
                }
            });
        ui.add_space(6.0);
        ui.horizontal_wrapped(|ui| {
            if old.is_empty() {
                if ui.button(tr("post-replace-yes")).clicked() {
                    answer = Some(Answer::Write { delete: false });
                }
            } else {
                for (key, delete) in [
                    ("post-leftover-remove", true),
                    ("post-leftover-keep", false),
                ] {
                    if ui.button(tr(key)).clicked() {
                        answer = Some(Answer::Write { delete });
                    }
                }
            }
            if ui.button(tr("post-replace-elsewhere")).clicked() {
                answer = Some(Answer::Elsewhere);
            }
            let cancel = ui.button(tr("unsaved-cancel"));
            if ctx.memory(|m| m.focused().is_none()) {
                cancel.request_focus();
            }
            if cancel.clicked() {
                answer = Some(Answer::Cancel);
            }
        });
    });
    if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
        answer = Some(Answer::Cancel);
    }
    answer
}
