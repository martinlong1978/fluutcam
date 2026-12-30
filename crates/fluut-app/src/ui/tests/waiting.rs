// SPDX-License-Identifier: MIT OR Apache-2.0

//! Edits made while a calculation runs wait until it ends (issue #154). They
//! count as unsaved changes from the moment they are made: closing and
//! replacing the project ask, what is written to a file holds them, and the
//! journal has them before they are applied.

use super::templates::select;
use super::*;
use crate::jobs::{CalcTargets, JobKind, Jobs, Outcome};
use crate::ui::project::request;
use crate::vm::unsaved::Next;
use fluut_core::Session;
use fluut_model::edit::Edit as ModelEdit;
use fluut_model::project::SetupKind;
use std::sync::mpsc::Sender;

type Win = Harness<'static, State>;

/// A window as the real one is, with a journal beside the project, that has
/// a copy of `block` open.
fn window(name: &str) -> (Win, PathBuf) {
    let file = super::lock::block(name);
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    FluutApp::new(ui.ctx(), None, None, Instant::now())
                        .with_jobs(Jobs::start_with(|| {}, true))
                })
                .frame(ui);
            },
            None,
        );
    h.step();
    open(&mut h, file.clone());
    assert!(!snapshot(&mut h).dirty);
    (h, file)
}

/// A calculation that does not end until the sender is dropped.
fn calculating(h: &mut Win) -> Sender<()> {
    let hold = app(h).jobs.hold();
    app(h).jobs.calculate(CalcTargets::Toolpaths(Vec::new()));
    h.run_steps(2);
    assert!(app(h).jobs.is_busy());
    hold
}

fn rename(h: &mut Win, name: &str) {
    let e = Edit::Model(ModelEdit::SetName(name.into()));
    app(h).jobs.edit(e);
    h.run_steps(2);
    assert_ne!(snapshot(h).project.name, name, "it waits");
}

fn close_request(h: &mut Win) {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(2);
}

fn button(h: &mut Win, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(2);
}

fn asks(h: &Win) -> bool {
    h.query_by_label("Unsaved changes").is_some()
}

fn stopped(h: &mut Win) -> bool {
    let r = app(h).jobs.running.as_ref().expect("a job runs");
    r.cx.cancel.is_cancelled()
}

fn name_in(file: &std::path::Path) -> String {
    Session::open(file, &[]).unwrap().project.name
}

#[test]
fn closing_asks_about_an_edit_that_waits_and_cancel_lets_the_work_go_on() {
    let (mut h, _) = window("wait-close");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    close_request(&mut h);
    assert!(asks(&h) && !app(&mut h).ui.closing);
    button(&mut h, "Cancel");
    assert!(!asks(&h) && !stopped(&mut h));
    drop(hold);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).project.name, "Waiting");
}

#[test]
fn an_edit_that_waits_without_a_job_is_asked_about_too() {
    let (mut h, _) = window("wait-no-job");
    let hold = app(&mut h).jobs.hold();
    rename(&mut h, "Waiting");
    close_request(&mut h);
    assert!(asks(&h) && !app(&mut h).ui.closing);
    drop(hold);
}

#[test]
fn a_job_that_changes_the_project_is_asked_about_while_it_runs() {
    let (mut h, _) = window("wait-add");
    let hold = app(&mut h).jobs.hold();
    app(&mut h).jobs.add_setup(SetupKind::ThreeAxis, None);
    close_request(&mut h);
    assert!(asks(&h) && !app(&mut h).ui.closing);
    drop(hold);
}

#[test]
fn a_calculation_alone_is_no_reason_to_ask() {
    let (mut h, _) = window("wait-calc-only");
    let hold = calculating(&mut h);
    // Library files are written already: reading them again is no change.
    app(&mut h).jobs.edit(Edit::ReloadDefinitions);
    app(&mut h).jobs.edit(Edit::ReloadToolLibraries);
    close_request(&mut h);
    assert!(!asks(&h) && app(&mut h).ui.pending.is_none());
    drop(hold);
}

#[test]
fn the_title_marks_an_edit_that_waits() {
    let (mut h, _) = window("wait-title");
    let hold = calculating(&mut h);
    assert!(h.query_by_label("block.fluut *").is_none());
    rename(&mut h, "Waiting");
    h.get_by_label("block.fluut *");
    drop(hold);
    settle(&mut h);
    h.get_by_label("block.fluut *");
}

#[test]
fn save_on_close_stops_the_calculation_and_saves_the_edit() {
    let (mut h, file) = window("wait-save");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    close_request(&mut h);
    button(&mut h, "Save");
    // Nobody waits for a long calculation only to close.
    assert!(stopped(&mut h));
    assert!(!app(&mut h).ui.closing);
    h.get_by_label_contains("Your changes are saved as soon as");
    drop(hold);
    settle(&mut h);
    assert!(app(&mut h).ui.closing);
    assert_eq!(name_in(&file), "Waiting");
}

#[test]
fn the_wait_before_a_save_can_be_cancelled() {
    let (mut h, file) = window("wait-save-cancel");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    close_request(&mut h);
    button(&mut h, "Save");
    h.get_by_label_contains("Your changes are saved as soon as");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(app(&mut h).ui.pending.is_none());
    drop(hold);
    settle(&mut h);
    assert!(!app(&mut h).ui.closing);
    assert!(snapshot(&mut h).dirty);
    assert_eq!(snapshot(&mut h).project.name, "Waiting");
    assert_ne!(name_in(&file), "Waiting");
}

#[test]
fn dont_save_on_close_does_not_wait_and_leaves_nothing_behind() {
    let (mut h, file) = window("wait-discard");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    close_request(&mut h);
    button(&mut h, "Don't save");
    assert!(app(&mut h).ui.closing);
    close_request(&mut h);
    drop(hold);
    drop(h);
    assert_eq!(Session::pending_recovery(&file), None);
    assert_ne!(name_in(&file), "Waiting");
}

/// The file dialog is a window of its own, so a calculation can be started
/// and edits made while it is open.
#[test]
fn opening_another_project_asks_about_an_edit_that_waits() {
    let (mut h, file) = window("wait-open");
    let other = super::lock::copy_of("boss", "wait-open-other");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    scripted(&mut h).answer(DialogKind::Open, other.clone());
    app(&mut h)
        .dialogs
        .request(DialogKind::Open, None, "block.fluut");
    h.run_steps(3);
    assert!(asks(&h));
    button(&mut h, "Save");
    assert!(stopped(&mut h));
    drop(hold);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).path, other);
    assert_eq!(name_in(&file), "Waiting");
}

#[test]
fn dont_save_goes_on_to_the_other_project_when_the_work_has_stopped() {
    let (mut h, file) = window("wait-open-discard");
    let other = super::lock::copy_of("boss", "wait-open-discard-other");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    let ctx = h.ctx.clone();
    let a = app(&mut h);
    request(&ctx, &mut a.jobs, &mut a.ui, Next::Open(other.clone()));
    h.run_steps(2);
    button(&mut h, "Don't save");
    assert!(stopped(&mut h));
    drop(hold);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).path, other);
    assert_eq!(Session::pending_recovery(&file), None);
}

#[test]
fn a_new_project_asks_about_an_edit_that_waits() {
    let (mut h, file) = window("wait-new");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    let new = file.with_file_name("new.fluut");
    let machine = fluut_core::ops::MACHINE_THREE_AXIS.to_owned();
    let ctx = h.ctx.clone();
    let a = app(&mut h);
    let next = Next::New(new.clone(), DisplayUnit::Mm, machine);
    request(&ctx, &mut a.jobs, &mut a.ui, next);
    h.run_steps(2);
    assert!(asks(&h) && !new.exists());
    button(&mut h, "Cancel");
    drop(hold);
    settle(&mut h);
    assert!(!new.exists());
    assert_eq!(snapshot(&mut h).project.name, "Waiting");
}

/// The open that nothing stands in the way of is not forgotten either.
#[test]
fn opening_during_a_calculation_with_nothing_unsaved_goes_on() {
    let (mut h, _) = window("wait-open-clean");
    let other = super::lock::copy_of("boss", "wait-open-clean-other");
    let hold = calculating(&mut h);
    let ctx = h.ctx.clone();
    let a = app(&mut h);
    request(&ctx, &mut a.jobs, &mut a.ui, Next::Open(other.clone()));
    h.run_steps(2);
    assert!(!asks(&h));
    drop(hold);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).path, other);
}

/// An edit for the project that is being left must not reach the next one.
#[test]
fn an_edit_made_while_another_project_opens_is_refused_in_the_open() {
    let (mut h, _) = window("wait-opening");
    let other = super::lock::copy_of("boss", "wait-opening-other");
    let was = name_in(&other);
    let hold = app(&mut h).jobs.hold();
    app(&mut h).jobs.open(other.clone());
    h.run_steps(2);
    let e = Edit::Model(ModelEdit::SetName("Astray".into()));
    app(&mut h).jobs.edit(e);
    drop(hold);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).path, other);
    assert_eq!(snapshot(&mut h).project.name, was);
    h.get_by_label_contains("Not changed: Another project was being opened");
}

/// The answer replaces the project without another question, so no command
/// may change it behind the question.
#[test]
fn the_keys_change_nothing_behind_a_question_about_a_project() {
    let (mut h, _) = window("wait-behind");
    let other = super::lock::copy_of("boss", "wait-behind-other");
    let _other = fluut_core::lock::ProjectLock::acquire(&other, false).unwrap();
    open(&mut h, other);
    h.get_by_label("Project in use");
    scripted(&mut h).answer(DialogKind::Import, super::boss_step());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    settle(&mut h);
    assert!(!snapshot(&mut h).dirty);
    button(&mut h, "Cancel");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::I);
    settle(&mut h);
    let last = format!("{:?}", app(&mut h).jobs.last);
    assert!(snapshot(&mut h).dirty, "{last}");
}

#[test]
fn a_waiting_edit_that_is_refused_brings_the_question_back() {
    let (mut h, file) = window("wait-refused");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    // The first of two is refused, so the last snapshot does not say so.
    let gone = ModelEdit::set_setup_field("no-such", "material", Some("\"Oak\""));
    app(&mut h).jobs.edit(Edit::Model(gone));
    rename(&mut h, "Waiting on");
    close_request(&mut h);
    button(&mut h, "Save");
    drop(hold);
    settle(&mut h);
    assert!(asks(&h) && !app(&mut h).ui.closing);
    h.get_by_label_contains("A change could not be made");
    assert_ne!(name_in(&file), "Waiting on");
    // The user knows now: Save saves the rest.
    button(&mut h, "Save");
    settle(&mut h);
    assert!(app(&mut h).ui.closing);
    assert_eq!(name_in(&file), "Waiting on");
}

/// A refusal that the status bar showed before the question is not news.
#[test]
fn an_edit_refused_before_the_question_does_not_come_back() {
    let (mut h, file) = window("wait-refused-before");
    for e in [
        ModelEdit::SetName("Renamed".into()),
        ModelEdit::set_setup_field("no-such", "material", Some("\"Oak\"")),
    ] {
        app(&mut h).jobs.edit(Edit::Model(e));
    }
    settle(&mut h);
    assert!(snapshot(&mut h).edit_error.is_some());
    close_request(&mut h);
    assert!(h.query_by_label_contains("A change could not").is_none());
    button(&mut h, "Save");
    settle(&mut h);
    assert!(!asks(&h) && app(&mut h).ui.closing);
    assert_eq!(name_in(&file), "Renamed");
}

/// Waits until the journal beside `file` offers `n` changes: it is written
/// off the window's thread.
fn kept(h: &mut Win, file: &std::path::Path, n: usize) {
    wait_for(h, "the waiting edits in the journal", |_| {
        Session::pending_recovery(file) == Some(n)
    });
}

/// `file` as a crash now would leave it, opened again and recovered.
fn after_a_crash(file: &std::path::Path) -> Session {
    let d = temp(&format!(
        "crash-{}",
        file.parent().unwrap().file_name().unwrap().display()
    ));
    let to = d.join("block.fluut");
    let journal = fluut_model::journal::journal_path;
    std::fs::copy(file, &to).unwrap();
    std::fs::copy(journal(file), journal(&to)).unwrap();
    let from = file.parent().unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let at = d.join(p.file_name().unwrap());
        if p.extension().is_some_and(|x| x == "step") {
            std::fs::copy(&p, &at).unwrap();
        } else if p.is_dir() {
            std::fs::create_dir_all(&at).unwrap();
            for f in std::fs::read_dir(&p).unwrap() {
                let f = f.unwrap().path();
                if f.is_file() {
                    std::fs::copy(&f, at.join(f.file_name().unwrap())).unwrap();
                }
            }
        }
    }
    let opts = fluut_core::OpenOptions {
        recover: true,
        ..Default::default()
    };
    Session::open_with(&to, &opts).unwrap()
}

#[test]
fn a_crash_during_a_calculation_keeps_the_edits_that_wait() {
    let (mut h, file) = window("wait-crash");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    // Two changes to one Setup, the second made from the same view as the
    // first (#131): both hold.
    let s = snapshot(&mut h);
    let setup = s.project.setups[0].id.clone();
    for (key, text) in [("name", "Upper side"), ("material", "Oak")] {
        let e = crate::change::setup_entry(&s, &setup, key, text).unwrap();
        app(&mut h).jobs.edit(e);
    }
    kept(&mut h, &file, 3);
    let r = after_a_crash(&file);
    assert_eq!(r.project.name, "Waiting");
    assert_eq!(r.project.setups[0].name, "Upper side");
    assert_eq!(r.project.setups[0].material.as_deref(), Some("Oak"));
    // Once they are made, each is there once.
    drop(hold);
    settle(&mut h);
    assert_eq!(Session::pending_recovery(&file), Some(3));
    let r = after_a_crash(&file);
    assert_eq!(r.project.name, "Waiting");
    assert_eq!(r.project.setups[0].name, "Upper side");
}

#[test]
fn a_waiting_edit_that_is_refused_leaves_nothing_to_recover() {
    let (mut h, file) = window("wait-crash-refused");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    kept(&mut h, &file, 1);
    app(&mut h)
        .jobs
        .edit(Edit::Model(ModelEdit::SetPost(Some("no/such@1".into()))));
    kept(&mut h, &file, 2);
    drop(hold);
    settle(&mut h);
    assert_eq!(Session::pending_recovery(&file), Some(1));
}

#[test]
fn a_template_holds_the_edits_that_wait() {
    let (mut h, file) = window("wait-template");
    let s = snapshot(&mut h);
    let setup = s.project.setups[0].id.clone();
    stage(&mut h, "SETUP");
    select(&mut h, Selection::Setup(setup.clone()));
    h.get_all_by_label("Save as template")
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    let hold = app(&mut h).jobs.hold();
    let e = crate::change::setup_entry(&s, &setup, "material", "Bog oak").unwrap();
    app(&mut h).jobs.edit(e);
    h.run_steps(2);
    h.get_by_label("Save template").click();
    h.run_steps(3);
    drop(hold);
    settle(&mut h);
    let dir = file.with_file_name("templates");
    let written = std::fs::read_dir(dir).unwrap().next().unwrap().unwrap();
    let text = std::fs::read_to_string(written.path()).unwrap();
    assert!(text.contains("Bog oak"), "{text}");
}

#[test]
fn save_holds_the_edits_that_wait() {
    let (mut h, file) = window("wait-plain-save");
    let hold = app(&mut h).jobs.hold();
    rename(&mut h, "Waiting");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    h.run_steps(2);
    drop(hold);
    settle(&mut h);
    assert_eq!(name_in(&file), "Waiting");
    assert!(!snapshot(&mut h).dirty);
}

/// Work that keeps the worker runs, and `Waiting` waits, when the Save as
/// dialog answers. A calculation does not keep it (#266), so it is marked as
/// one that does, as an import is.
fn save_as_during_a_calculation(name: &str) -> (Win, PathBuf, Sender<()>) {
    let (mut h, file) = window(name);
    let to = file.with_file_name("copy.fluut");
    let hold = calculating(&mut h);
    rename(&mut h, "Waiting");
    app(&mut h).jobs.running.as_mut().unwrap().apart = false;
    scripted(&mut h).answer(DialogKind::SaveAs, to.clone());
    app(&mut h)
        .dialogs
        .request(DialogKind::SaveAs, None, "block.fluut");
    h.run_steps(3);
    h.get_by_label_contains("copy.fluut is saved as soon as");
    assert!(!stopped(&mut h), "the calculation goes on");
    (h, to, hold)
}

#[test]
fn save_as_waits_for_work_that_keeps_the_worker_which_can_be_stopped() {
    let (mut h, to, hold) = save_as_during_a_calculation("wait-save-as");
    // The file is not written yet, so the window does not close over it.
    close_request(&mut h);
    assert!(!app(&mut h).ui.closing);
    button(&mut h, "Stop the work now");
    assert!(stopped(&mut h));
    drop(hold);
    settle(&mut h);
    assert_eq!(name_in(&to), "Waiting");
    assert_eq!(snapshot(&mut h).path, to);
    assert!(app(&mut h).ui.pending.is_none() && !app(&mut h).ui.closing);
    assert!(matches!(
        app(&mut h).jobs.last,
        Some((JobKind::Save, Outcome::Saved { .. }))
    ));
}

#[test]
fn save_as_that_waits_can_be_cancelled() {
    let (mut h, to, hold) = save_as_during_a_calculation("wait-save-as-cancel");
    button(&mut h, "Cancel");
    assert!(app(&mut h).ui.pending.is_none() && !stopped(&mut h));
    drop(hold);
    settle(&mut h);
    assert!(!to.exists());
    assert!(snapshot(&mut h).dirty);
}
