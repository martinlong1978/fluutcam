// SPDX-License-Identifier: MIT OR Apache-2.0

//! A job that never looks for a cancel costs no work (#266): Save works while
//! it runs, Cancel gives the window back, its late result is thrown away, the
//! window closes, and edits made meanwhile are in the journal.
//!
//! [`crate::jobs::Jobs::stick`] makes such a job: it keeps every thread of its
//! pool until the sender is dropped, whatever it is asked, and then runs to its
//! end.

use super::*;
use crate::jobs::{CalcTargets, JobKind, Jobs, Outcome, PostRequest};
use crate::session::ToolpathStatus;
use fluut_core::Session;
use fluut_model::edit::Edit as ModelEdit;
use std::sync::mpsc::Sender;

type Win = Harness<'static, State>;

/// A window as the real one is, with a journal, a lock and kept toolpaths,
/// that has a copy of `block` open.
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
    app(&mut h).jobs.grace = Duration::from_millis(100);
    (h, file)
}

/// Runs frames until `done`.
fn until(h: &mut Win, what: &str, mut done: impl FnMut(&mut Win) -> bool) {
    let start = Instant::now();
    loop {
        h.step();
        if done(h) {
            return;
        }
        assert!(start.elapsed() < Duration::from_secs(120), "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A calculation of everything that does not end until the sender is dropped.
fn stuck(h: &mut Win) -> Sender<bool> {
    let held = app(h).jobs.stick();
    app(h).jobs.calculate(CalcTargets::All);
    h.run_steps(2);
    assert!(app(h).jobs.is_busy());
    held
}

fn edit_name(h: &mut Win, name: &str) {
    let e = Edit::Model(ModelEdit::SetName(name.into()));
    app(h).jobs.edit(e);
}

/// Makes the edit while the job runs.
fn rename(h: &mut Win, name: &str) {
    edit_name(h, name);
    until(h, "the edit is made", |h| snapshot(h).project.name == name);
}

/// **Cancel**, then until the window has dropped the job.
fn dropped(h: &mut Win) {
    app(h).jobs.cancel();
    until(h, "the job is dropped", |h| !app(h).jobs.is_busy());
    assert_eq!(last(h), Some(Outcome::Abandoned));
}

fn last(h: &mut Win) -> Option<Outcome> {
    app(h).jobs.last.as_ref().map(|(_, o)| o.clone())
}

fn name_in(file: &std::path::Path) -> String {
    Session::open(file, &[]).unwrap().project.name
}

fn kept_results(file: &std::path::Path) -> usize {
    let dir = fluut_core::cache::cache_dir(file);
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    all.filter(|e| e.path().extension().is_some_and(|x| x == "tpr"))
        .count()
}

fn statuses(h: &mut Win) -> Vec<ToolpathStatus> {
    let s = snapshot(h);
    s.project.setups[0]
        .toolpaths
        .iter()
        .map(|t| s.status(&t.id))
        .collect()
}

#[test]
fn save_and_save_as_work_while_a_job_hangs() {
    let (mut h, file) = window("apart-save");
    let held = stuck(&mut h);
    rename(&mut h, "During");
    h.get_by_label("block.fluut *");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    until(&mut h, "saved", |h| !app(h).jobs.unsaved());
    assert_eq!(name_in(&file), "During");
    h.get_by_label("block.fluut");
    assert!(app(&mut h).jobs.is_busy(), "the job runs on");

    let other = file.with_file_name("other.fluut");
    scripted(&mut h).answer(DialogKind::SaveAs, other.clone());
    rename(&mut h, "Again");
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::S,
    );
    until(&mut h, "saved as", |h| {
        !app(h).jobs.unsaved() && snapshot(h).path == other
    });
    assert_eq!(name_in(&other), "Again");

    // The job ends and applies its result: the mark stays right.
    drop(held);
    settle(&mut h);
    assert!(matches!(last(&mut h), Some(Outcome::Calculated { .. })));
    assert!(!app(&mut h).jobs.unsaved());
    assert!(statuses(&mut h).contains(&ToolpathStatus::Done));
    assert!(kept_results(&other) > 0);
}

#[test]
fn cancel_gives_the_window_back() {
    let (mut h, file) = window("apart-cancel");
    let held = stuck(&mut h);
    dropped(&mut h);
    assert_eq!(app(&mut h).jobs.running.as_ref().map(|r| r.kind), None);
    h.get_by_label_contains("The job did not stop");

    rename(&mut h, "After");
    app(&mut h).jobs.undo();
    settle(&mut h);
    assert_eq!(snapshot(&mut h).project.name, "Block");
    app(&mut h).jobs.save();
    settle(&mut h);
    // The dropped job keeps its threads: these have their own.
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    assert!(matches!(last(&mut h), Some(Outcome::Calculated { count }) if count > 0));
    let out = file.with_file_name("out.ngc");
    app(&mut h).jobs.post(request_to(&out));
    settle(&mut h);
    assert!(out.is_file(), "{:?}", last(&mut h));
    drop(held);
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

fn request_to(out: &std::path::Path) -> PostRequest {
    PostRequest {
        post: None,
        output: Some(out.to_owned()),
        date: "2026-01-01".into(),
        time: "00:00".into(),
    }
}

#[test]
fn a_late_result_is_thrown_away_also_behind_a_new_calculation() {
    let (mut h, file) = window("apart-late");
    let first = stuck(&mut h);
    dropped(&mut h);
    let second = stuck(&mut h);
    let seen = app(&mut h).jobs.discarded;

    // The first runs to its end now.
    drop(first);
    until(&mut h, "thrown away", |h| app(h).jobs.discarded > seen + 1);
    // Its end came last: wait for all of it.
    let mut quiet = app(&mut h).jobs.discarded;
    until(&mut h, "all of it", |h| {
        std::thread::sleep(Duration::from_millis(300));
        h.step();
        let now = app(h).jobs.discarded;
        std::mem::replace(&mut quiet, now) == now
    });
    let running = app(&mut h).jobs.running.as_ref().map(|r| r.kind);
    assert_eq!(running, Some(JobKind::Calculate));
    assert!(
        statuses(&mut h)
            .iter()
            .all(|s| *s == ToolpathStatus::NotCalculated),
        "{:?}",
        statuses(&mut h)
    );
    assert_eq!(kept_results(&file), 0);
    drop(second);
    settle(&mut h);
    assert!(kept_results(&file) > 0);
}

#[test]
fn a_late_panic_is_thrown_away() {
    let (mut h, _) = window("apart-panic");
    let held = stuck(&mut h);
    dropped(&mut h);
    let before = last(&mut h);
    let seen = app(&mut h).jobs.discarded;
    held.send(true).unwrap();
    drop(held);
    until(&mut h, "thrown away", |h| app(h).jobs.discarded > seen);
    assert_eq!(last(&mut h), before);
    rename(&mut h, "Still works");
}

#[test]
fn a_panic_of_the_running_job_fails_it_and_nothing_else() {
    let (mut h, _) = window("apart-panic-now");
    let held = stuck(&mut h);
    held.send(true).unwrap();
    drop(held);
    settle(&mut h);
    assert!(matches!(last(&mut h), Some(Outcome::Failed(_))));
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    assert!(matches!(last(&mut h), Some(Outcome::Calculated { .. })));
}

#[test]
fn a_dropped_post_writes_nothing() {
    let (mut h, file) = window("apart-post");
    let held = app(&mut h).jobs.stick();
    let out = file.with_file_name("late.ngc");
    app(&mut h).jobs.post(request_to(&out));
    h.run_steps(2);
    dropped(&mut h);
    let seen = app(&mut h).jobs.discarded;
    drop(held);
    // Its end is the last it says.
    let mut quiet = seen;
    until(&mut h, "all of it", |h| {
        std::thread::sleep(Duration::from_millis(300));
        h.step();
        let now = app(h).jobs.discarded;
        now > seen && std::mem::replace(&mut quiet, now) == now
    });
    assert!(!out.exists());
    assert_eq!(last(&mut h), Some(Outcome::Abandoned));
}

#[test]
fn closing_works_while_a_job_hangs() {
    let (mut h, file) = window("apart-close");
    let held = stuck(&mut h);
    rename(&mut h, "Not saved");
    close_request(&mut h);
    h.get_by_label("Unsaved changes");
    h.get_all_by_label("Don't save").last().unwrap().click();
    h.run_steps(2);
    assert!(app(&mut h).ui.closing);
    // The window then asks to close again, and is let through.
    close_request(&mut h);
    let lock = fluut_core::lock::lock_path(&file);
    let journal = fluut_model::journal::journal_path(&file);
    assert!(lock.exists());
    // The process ends after the window: nothing may wait for the job.
    let start = Instant::now();
    drop(h);
    assert!(
        start.elapsed() < Duration::from_secs(2),
        "{:?}",
        start.elapsed()
    );
    assert!(!lock.exists(), "the lock file is removed");
    assert!(!journal.exists(), "nothing to recover");
    assert_eq!(name_in(&file), "Block");
    drop(held);
}

#[test]
fn save_on_closing_saves_while_a_job_hangs() {
    let (mut h, file) = window("apart-close-save");
    let held = stuck(&mut h);
    rename(&mut h, "Kept");
    close_request(&mut h);
    h.get_all_by_label("Save").last().unwrap().click();
    until(&mut h, "closes", |h| app(h).ui.closing);
    assert_eq!(name_in(&file), "Kept");
    drop(held);
}

#[test]
fn an_edit_made_while_a_job_runs_is_in_the_journal_before_it_ends() {
    let (mut h, file) = window("apart-journal");
    let held = stuck(&mut h);
    rename(&mut h, "Journalled");
    assert_eq!(Session::pending_recovery(&file), Some(1));
    assert!(app(&mut h).jobs.is_busy());
    drop(held);
}

#[test]
fn a_job_of_a_project_that_was_left_says_nothing_to_the_next() {
    let (mut h, _) = window("apart-left");
    let other = super::lock::block("apart-left-next");
    let held = stuck(&mut h);
    dropped(&mut h);
    let seen = app(&mut h).jobs.discarded;
    open(&mut h, other.clone());
    drop(held);
    until(&mut h, "thrown away", |h| app(h).jobs.discarded > seen);
    assert!(
        statuses(&mut h)
            .iter()
            .all(|s| *s == ToolpathStatus::NotCalculated),
        "{:?}",
        statuses(&mut h)
    );
    assert_eq!(kept_results(&other), 0);
}
