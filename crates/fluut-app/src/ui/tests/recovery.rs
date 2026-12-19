// SPDX-License-Identifier: MIT OR Apache-2.0

//! Autosave in the window (issue #65): every edit is journalled, and
//! opening a project that a crash left changes in offers to recover them.

use super::*;
use crate::jobs::{JobKind, Jobs, Outcome, Recovery};
use fluut_model::journal::journal_path;

/// A window whose worker journals its edits, as the real one does.
fn journalled() -> Harness<'static, State> {
    Harness::builder()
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
        )
}

/// A project `name` in a fresh folder with a Setup added and no save since:
/// the state a crash would leave. The window that made it is dropped
/// without being closed.
fn crashed(name: &str) -> (PathBuf, PathBuf) {
    let d = temp(name);
    let file = d.join(format!("{name}.fluut"));
    let mut h = journalled();
    h.step();
    app(&mut h).jobs.new_project(
        file.clone(),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    settle(&mut h);
    app(&mut h)
        .jobs
        .add_setup(fluut_model::project::SetupKind::ThreeAxis, None);
    settle(&mut h);
    assert!(snapshot(&mut h).dirty);
    assert!(journal_path(&file).is_file());
    drop(h);
    (d, file)
}

fn close_request(h: &mut Harness<'static, State>) {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(2);
}

fn button(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(2);
}

#[test]
fn opening_after_a_crash_offers_to_recover_and_opens_nothing_yet() {
    let (_d, file) = crashed("rec-offer");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    h.get_by_label("Recover unsaved changes?");
    h.get_by_label_contains("rec-offer.fluut properly last time");
    assert!(app(&mut h).jobs.snapshot.is_none());
    assert!(matches!(
        app(&mut h).jobs.last,
        Some((JobKind::Open, Outcome::RecoveryOffered(_)))
    ));
    // The journal is still there.
    assert!(journal_path(&file).is_file());
}

#[test]
fn recover_opens_the_project_with_the_changes_still_unsaved() {
    let (_d, file) = crashed("rec-recover");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    let snap = snapshot(&mut h);
    assert_eq!(snap.project.setups.len(), 1);
    assert!(snap.dirty, "the recovered changes are not saved yet");
    h.get_by_label_contains("unsaved changes recovered");
    // The file on disk is as it was saved.
    assert!(
        !std::fs::read_to_string(&file)
            .unwrap()
            .contains("[[setup]]")
    );
    // Closing now asks, as for any unsaved change.
    close_request(&mut h);
    h.get_by_label("Unsaved changes");
}

#[test]
fn discard_opens_the_project_as_saved_and_removes_the_journal() {
    let (_d, file) = crashed("rec-discard");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Discard changes");
    settle(&mut h);
    let snap = snapshot(&mut h);
    assert!(snap.project.setups.is_empty());
    assert!(!snap.dirty);
    h.get_by_label("Opened rec-discard.fluut");
    // The session that is open now has a journal with no records.
    assert_eq!(fluut_core::Session::pending_recovery(&file), None);
}

#[test]
fn not_now_keeps_the_journal_and_the_open_project() {
    let (_d, file) = crashed("rec-later");
    // A copy: the window locks and journals what it opens.
    let other = super::lock::block("rec-later-other");
    let mut h = journalled();
    h.step();
    open(&mut h, other.clone());
    assert_eq!(snapshot(&mut h).path, other);
    open(&mut h, file.clone());
    h.get_by_label("Recover unsaved changes?");
    button(&mut h, "Not now");
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    // The project that was open stays; the journal is kept for next time.
    assert_eq!(snapshot(&mut h).path, other);
    assert_eq!(fluut_core::Session::pending_recovery(&file), Some(1));
}

#[test]
fn keys_answer_the_recovery_question() {
    let (_d, file) = crashed("rec-keys");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    open(&mut h, file.clone());
    h.key_press(egui::Key::R);
    settle(&mut h);
    assert_eq!(snapshot(&mut h).project.setups.len(), 1);
}

#[test]
fn a_second_crash_after_recovering_keeps_the_changes() {
    let (_d, file) = crashed("rec-twice");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    drop(h);
    assert_eq!(fluut_core::Session::pending_recovery(&file), Some(1));
}

#[test]
fn closing_without_saving_leaves_nothing_to_recover() {
    let (_d, file) = crashed("rec-close");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    close_request(&mut h);
    button(&mut h, "Don't save");
    assert!(app(&mut h).ui.closing);
    // The window closes: the next request goes through.
    close_request(&mut h);
    assert_eq!(fluut_core::Session::pending_recovery(&file), None);
    assert!(!journal_path(&file).exists());
}

#[test]
fn saving_clears_the_journal() {
    let (_d, file) = crashed("rec-save");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    app(&mut h).jobs.save();
    settle(&mut h);
    assert!(!snapshot(&mut h).dirty);
    assert_eq!(fluut_core::Session::pending_recovery(&file), None);
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("[[setup]]")
    );
}

#[test]
fn opening_another_project_with_dont_save_leaves_nothing_to_recover() {
    let (_d, file) = crashed("rec-switch");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    // Open another project: the question comes first, and Don't save
    // throws the changes away.
    let other = super::lock::block("rec-switch-other");
    scripted(&mut h).answer(DialogKind::Open, other.clone());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    settle(&mut h);
    h.run_steps(2);
    button(&mut h, "Don't save");
    settle(&mut h);
    assert_eq!(snapshot(&mut h).path, other);
    assert_eq!(fluut_core::Session::pending_recovery(&file), None);
    assert!(!journal_path(&file).exists());
}

#[test]
fn reopening_the_open_project_does_not_offer_its_own_journal() {
    let (_d, file) = crashed("rec-self");
    let mut h = journalled();
    h.step();
    open(&mut h, file.clone());
    button(&mut h, "Recover");
    settle(&mut h);
    // The window asks about the unsaved changes before it opens anything;
    // once they are given up, the open project's own journal is no crash's.
    app(&mut h).jobs.open_with(file.clone(), Recovery::Ask);
    settle(&mut h);
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    assert!(!snapshot(&mut h).dirty);
}

#[test]
fn the_crash_report_dialog_comes_before_the_recovery_question() {
    let (d, file) = crashed("rec-after-report");
    let reports = d.join("crashes");
    fluut_core::crash::write_report_for(
        &reports,
        1,
        2,
        "FluutCAM crash report\nApplication: fluutcam\nCrash: abort\n",
    )
    .unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .build_ui_state(
            move |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    FluutApp::new(ui.ctx(), None, None, Instant::now())
                        .with_jobs(Jobs::start_with(|| {}, true))
                        .with_crash_reports(&reports)
                })
                .frame(ui);
            },
            None,
        );
    h.step();
    app(&mut h).jobs.open(file);
    settle(&mut h);
    h.run_steps(2);
    h.get_by_label("FluutCAM stopped unexpectedly");
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    button(&mut h, "Dismiss");
    h.get_by_label("Recover unsaved changes?");
}
