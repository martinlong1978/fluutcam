// SPDX-License-Identifier: MIT OR Apache-2.0

//! The unsaved-changes question in the window (issue #31): closing, New and
//! Open with changes ask Save, Don't save or Cancel.

use super::*;
use crate::vm::unsaved::Next;
use egui::ViewportEvent;

/// A new project, `name`, with a model imported, so it has unsaved changes.
fn dirty(name: &str) -> (Harness<'static, State>, PathBuf) {
    let d = temp(name);
    let mut h = harness();
    h.step();
    app(&mut h).jobs.new_project(
        d.join(name),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    settle(&mut h);
    app(&mut h).jobs.import_model(boss_step());
    settle(&mut h);
    assert!(snapshot(&mut h).dirty);
    (h, d)
}

fn close_request(h: &mut Harness<'static, State>) {
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(ViewportEvent::Close);
    h.run_steps(2);
}

/// The button of the question (the ribbon has a Save and a Cancel too, and
/// the question is drawn last).
fn button(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(2);
}

#[test]
fn closing_with_unsaved_changes_asks_and_cancel_keeps_everything() {
    let (mut h, _d) = dirty("close-cancel");
    close_request(&mut h);
    h.get_by_label("Unsaved changes");
    h.get_by_label_contains("close-cancel.fluut has changes that are not saved");
    assert!(!app(&mut h).ui.closing);
    button(&mut h, "Cancel");
    assert!(h.query_by_label("Unsaved changes").is_none());
    assert!(app(&mut h).ui.pending.is_none() && !app(&mut h).ui.closing);
    assert!(snapshot(&mut h).dirty);
}

#[test]
fn closing_with_no_changes_does_not_ask() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    assert!(!snapshot(&mut h).dirty);
    close_request(&mut h);
    assert!(h.query_by_label("Unsaved changes").is_none());
    assert!(app(&mut h).ui.pending.is_none());
}

#[test]
fn dont_save_closes_and_leaves_the_file_alone() {
    let (mut h, d) = dirty("close-discard");
    let before = std::fs::read(snapshot(&mut h).path.clone()).unwrap();
    close_request(&mut h);
    button(&mut h, "Don't save");
    assert!(app(&mut h).ui.closing);
    assert_eq!(
        std::fs::read(d.join("close-discard.fluut")).unwrap(),
        before
    );
}

#[test]
fn save_saves_then_closes() {
    let (mut h, _d) = dirty("close-save");
    close_request(&mut h);
    button(&mut h, "Save");
    settle(&mut h);
    assert!(!snapshot(&mut h).dirty);
    assert!(app(&mut h).ui.closing);
}

#[test]
fn keys_answer_the_question() {
    let (mut h, _d) = dirty("close-keys");
    close_request(&mut h);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(app(&mut h).ui.pending.is_none() && !app(&mut h).ui.closing);
    close_request(&mut h);
    h.key_press(egui::Key::D);
    h.run_steps(2);
    assert!(app(&mut h).ui.closing);
    let (mut h, _d) = dirty("close-keys-s");
    close_request(&mut h);
    h.key_press(egui::Key::S);
    settle(&mut h);
    assert!(!snapshot(&mut h).dirty && app(&mut h).ui.closing);
}

#[test]
fn enter_presses_save_the_default_button() {
    let (mut h, _d) = dirty("close-enter");
    close_request(&mut h);
    h.key_press(egui::Key::Enter);
    settle(&mut h);
    assert!(!snapshot(&mut h).dirty && app(&mut h).ui.closing);
}

#[test]
fn a_failed_save_shows_its_error_and_does_not_close() {
    let (mut h, d) = dirty("close-fail");
    // The project file is gone, and the Save as answers with a place that
    // cannot hold a file: its folder is a file.
    std::fs::remove_file(snapshot(&mut h).path.clone()).unwrap();
    std::fs::write(d.join("blocker"), "x").unwrap();
    scripted(&mut h).answer(DialogKind::SaveAs, d.join("blocker/out.fluut"));
    close_request(&mut h);
    button(&mut h, "Save");
    settle(&mut h);
    assert!(snapshot(&mut h).dirty);
    assert!(!app(&mut h).ui.closing && app(&mut h).ui.pending.is_none());
    assert!(matches!(
        app(&mut h).jobs.last,
        Some((crate::jobs::JobKind::Save, crate::jobs::Outcome::Failed(_)))
    ));
    assert!(h.query_by_label_contains("Failed").is_some());
}

#[test]
fn save_asks_where_when_the_project_has_no_file() {
    let (mut h, d) = dirty("close-as");
    std::fs::remove_file(snapshot(&mut h).path.clone()).unwrap();
    let to = d.join("elsewhere.fluut");
    scripted(&mut h).answer(DialogKind::SaveAs, to.clone());
    close_request(&mut h);
    button(&mut h, "Save");
    settle(&mut h);
    assert_eq!(
        scripted(&mut h).asked().last().unwrap().kind,
        DialogKind::SaveAs
    );
    assert!(to.is_file());
    assert!(!snapshot(&mut h).dirty);
    assert!(app(&mut h).ui.closing);
}

#[test]
fn cancelling_save_as_cancels_the_close() {
    let (mut h, _d) = dirty("close-as-cancel");
    std::fs::remove_file(snapshot(&mut h).path.clone()).unwrap();
    // No answer is scripted: the dialog is cancelled.
    scripted(&mut h);
    close_request(&mut h);
    button(&mut h, "Save");
    settle(&mut h);
    assert_eq!(
        scripted(&mut h).asked().last().unwrap().kind,
        DialogKind::SaveAs
    );
    assert!(snapshot(&mut h).dirty);
    assert!(app(&mut h).ui.pending.is_none() && !app(&mut h).ui.closing);
}

#[test]
fn the_question_says_when_closing_stops_a_calculation() {
    use crate::jobs::{JobCx, JobKind, Running};
    let (mut h, _d) = dirty("close-running");
    // A calculation that runs while the question shows (set by hand: the
    // worker would finish it before the next frame).
    let cx = JobCx {
        id: 9_999,
        cancel: Default::default(),
        progress: Default::default(),
    };
    app(&mut h).jobs.running = Some(Running {
        cx,
        kind: JobKind::Calculate,
        toolpath: None,
        subject: String::new(),
        apart: false,
    });
    close_request(&mut h);
    h.get_by_label_contains("Closing the window stops it.");
    // Open does not stop work, so it says nothing.
    app(&mut h).ui.pending = Some(crate::vm::unsaved::Guard::new(Next::Open("x".into())));
    h.run_steps(2);
    assert!(
        h.query_by_label_contains("Closing the window stops it.")
            .is_none()
    );
}

#[test]
fn new_and_open_ask_and_keep_the_work_on_cancel() {
    let (mut h, d) = dirty("replace");
    scripted(&mut h).answer(DialogKind::Open, project("block"));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    settle(&mut h);
    h.run_steps(2);
    h.get_by_label("Unsaved changes");
    button(&mut h, "Cancel");
    assert_eq!(snapshot(&mut h).project.name, "replace");
    // Save, then the project is opened.
    scripted(&mut h).answer(DialogKind::Open, project("block"));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::O);
    settle(&mut h);
    h.run_steps(2);
    button(&mut h, "Save");
    settle(&mut h);
    h.get_by_label("Opened block.fluut");
    assert!(d.join("replace.fluut").is_file());
}
