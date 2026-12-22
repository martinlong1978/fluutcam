// SPDX-License-Identifier: MIT OR Apache-2.0

//! Where Post writes (#69). The program is made first, so the window knows
//! how many files it is: one file opens the system's Save dialog, several
//! its folder dialog. The files are named as `fluut post` names them, and
//! before any of them is replaced the window lists them all and asks.

use super::UiState;
use crate::dialogs::{DialogKind, Dialogs, Picked};
use crate::jobs::{Jobs, PostRequest, Program};
use crate::text::{tr, tr_args};
use eframe::egui;
use fluut_core::post_files;
use std::path::{Path, PathBuf};

/// A program waiting for its place.
#[derive(Clone, Debug)]
pub struct Posting {
    program: Program,
    step: Step,
}

#[derive(Clone, PartialEq, Debug)]
enum Step {
    /// Open the dialog once no other is showing.
    Ask,
    /// The dialog is open.
    Choosing,
    /// Files would be replaced: ask.
    Confirm(Vec<PathBuf>),
    /// Write once the worker is free.
    Write(Vec<PathBuf>),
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
    w.step = if !confirmed && files.iter().any(|f| f.exists()) {
        Step::Confirm(files)
    } else {
        Step::Write(files)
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
        state.posting = Some(Posting {
            program,
            step: Step::Ask,
        });
    }
    let Some(mut w) = state.posting.take() else {
        return;
    };
    if let Step::Confirm(files) = &w.step {
        match ask_replace(ctx, files) {
            Some(Answer::Replace) => w.step = Step::Write(files.clone()),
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
        Step::Write(files) if !jobs.is_busy() => {
            jobs.write_program(w.program, files.clone());
            return;
        }
        _ => {}
    }
    state.posting = Some(w);
}

#[derive(Copy, Clone)]
enum Answer {
    Replace,
    Elsewhere,
    Cancel,
}

/// Which files will be written, and which of them are there already. Esc
/// cancels; no key replaces.
fn ask_replace(ctx: &egui::Context, files: &[PathBuf]) -> Option<Answer> {
    let mut answer = None;
    let folder = files
        .first()
        .and_then(|f| f.parent())
        .map_or_else(String::new, |d: &Path| d.display().to_string());
    egui::Modal::new(egui::Id::new("ReplaceProgramModal")).show(ctx, |ui| {
        ui.set_max_width(460.0);
        ui.heading(tr("post-replace-title"));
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
            });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button(tr("post-replace-yes")).clicked() {
                answer = Some(Answer::Replace);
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
