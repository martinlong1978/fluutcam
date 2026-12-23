// SPDX-License-Identifier: MIT OR Apache-2.0

//! Saved results and the project lock in the window (issue #66): a project
//! opens with its calculated toolpaths, and a project another FluutCAM has
//! open opens read-only.

use super::*;
use crate::jobs::{CalcTargets, JobKind, Jobs, LockChoice, Outcome, Recovery};
use crate::session::ToolpathStatus;
use fluut_core::lock::{ProjectLock, lock_path};
use std::path::{Path, PathBuf};

/// A window whose worker journals, caches results and locks, as the real
/// one does.
fn persisting() -> Harness<'static, State> {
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

/// The `block` reference project, copied into a fresh folder.
pub(super) fn block(name: &str) -> PathBuf {
    copy_of("block", name)
}

/// The reference project `id`, copied into the fresh folder `name`.
pub(super) fn copy_of(id: &str, name: &str) -> PathBuf {
    let d = temp(name);
    let from = project(id).parent().unwrap().to_owned();
    for e in walk(&from) {
        let to = d.join(e.strip_prefix(&from).unwrap());
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::copy(&e, &to).unwrap();
    }
    d.join(format!("{id}.fluut"))
}

fn walk(d: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(d).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(walk(&p));
        } else {
            out.push(p);
        }
    }
    out
}

fn ids(s: &crate::session::Snapshot) -> Vec<String> {
    s.project
        .setups
        .iter()
        .flat_map(|s| s.toolpaths.iter().map(|t| t.id.clone()))
        .collect()
}

#[test]
fn a_project_opens_with_its_saved_results() {
    let file = block("lock_results");
    let mut j = Jobs::start_with(|| {}, true);
    j.open(file.clone());
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));
    j.calculate(CalcTargets::All);
    assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
    j.save();
    j.wait();
    let before = j.snapshot.clone().unwrap();
    drop(j);
    assert!(!lock_path(&file).exists(), "closing releases the lock");
    assert!(fluut_core::cache::cache_dir(&file).is_dir());

    let mut j = Jobs::start_with(|| {}, true);
    j.open(file.clone());
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));
    let s = j.snapshot.clone().unwrap();
    for id in ids(&s) {
        assert!(
            matches!(
                s.status(&id),
                ToolpathStatus::Done | ToolpathStatus::Warning
            ),
            "{id}: {:?}",
            s.status(&id)
        );
        assert!(s.paths.contains_key(&id), "{id} is drawn");
        assert_eq!(s.stats.get(&id), before.stats.get(&id), "{id}");
        assert_eq!(s.diagnostics(&id), before.diagnostics(&id), "{id}");
    }
    // Calculating takes them, and calculates nothing.
    j.calculate(CalcTargets::All);
    j.wait();
    assert_eq!(j.snapshot.clone().unwrap().stats, before.stats);
}

/// Calculates and saves `file`, then changes its first toolpath in the
/// file itself. Returns the snapshot before and the id of that toolpath.
fn saved_then_changed(
    file: &std::path::Path,
) -> (std::sync::Arc<crate::session::Snapshot>, String) {
    let mut j = Jobs::start_with(|| {}, true);
    j.open(file.to_path_buf());
    j.wait();
    j.calculate(CalcTargets::All);
    assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
    j.save();
    j.wait();
    let before = j.snapshot.clone().unwrap();
    drop(j);
    let text = std::fs::read_to_string(file).unwrap();
    let mut project = fluut_model::project::read(&text).unwrap().project;
    let id = ids(&before)[0].clone();
    project
        .toolpath_mut(&id)
        .unwrap()
        .params
        .set(
            "passes.stock_to_leave",
            Some(fluut_model::PValue::Num(fluut_model::Num::float(0.7))),
        )
        .unwrap();
    std::fs::write(file, fluut_model::project::write(&project)).unwrap();
    (before, id)
}

#[test]
fn a_saved_result_that_no_longer_fits_opens_stale_and_dimmed() {
    let file = block("lock_stale_results");
    let (before, id) = saved_then_changed(&file);
    let mut h = persisting();
    h.step();
    open(&mut h, file.clone());
    settle(&mut h);
    let s = snapshot(&mut h);
    assert_eq!(s.status(&id), ToolpathStatus::Stale);
    // Its old passes are drawn, marked as old, and count for nothing.
    let (lines, old) = s.drawn(&id).unwrap();
    assert!(old);
    assert_eq!(lines.lines.points, before.paths[&id].lines.points);
    assert!(!s.paths.contains_key(&id));
    assert!(!s.stats.contains_key(&id) && !s.times.contains_key(&id));
    assert!(s.sims.is_empty());
    let all = crate::vm::timeline::Program::new(&s);
    let clip = all.clips.iter().find(|c| c.toolpath == id).unwrap();
    assert_eq!(clip.status, crate::vm::tree::RowStatus::Stale);
    let calculated: f64 = s.times.values().sum();
    assert!(calculated < before.times.values().sum::<f64>());
    // The Browser says so.
    assert!(
        h.query_all_by_label_contains("Inputs changed: recalculate")
            .next()
            .is_some()
    );
    // Calculated again, it is drawn as usual.
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let s = snapshot(&mut h);
    assert!(!s.drawn(&id).unwrap().1);
    assert!(s.stale_paths.is_empty());
}

/// Post and Simulate straight after the open calculate first: the same
/// program and simulation as a project with no saved results.
#[test]
fn post_and_simulate_do_not_use_a_stale_result() {
    let file = block("lock_stale_used");
    let (before, id) = saved_then_changed(&file);
    let program = |persist: bool, name: &str| {
        let out = file.with_file_name(name);
        let mut j = Jobs::start_with(|| {}, persist);
        j.open(file.clone());
        j.wait();
        let s = j.snapshot.clone().unwrap();
        assert_eq!(s.status(&id) == ToolpathStatus::Stale, persist);
        j.post(crate::jobs::PostRequest {
            post: Some("fluut/linuxcnc".into()),
            output: Some(out.clone()),
            date: "2026-12-22".into(),
            time: "12:00:00".into(),
        });
        assert!(
            matches!(j.wait(), Some(Outcome::Posted { .. })),
            "{:?}",
            j.last
        );
        let paths = |s: &crate::session::Snapshot| s.paths[&id].lines.points.clone();
        assert_ne!(
            paths(&j.snapshot.clone().unwrap()),
            before.paths[&id].lines.points
        );
        std::fs::read_to_string(out).unwrap()
    };
    // Without the saved results first: the second run stores new ones.
    let want = program(false, "fresh.nc");
    assert_eq!(program(true, "saved.nc"), want);

    std::fs::remove_dir_all(file.parent().unwrap()).unwrap();
    let file = block("lock_stale_used");
    let (_, id) = saved_then_changed(&file);
    let simulated = |persist: bool| {
        let mut j = Jobs::start_with(|| {}, persist);
        j.open(file.clone());
        j.wait();
        assert!(j.snapshot.clone().unwrap().sims.is_empty());
        j.simulate("s1");
        assert!(
            matches!(j.wait(), Some(Outcome::Simulated { .. })),
            "{:?}",
            j.last
        );
        let s = j.snapshot.clone().unwrap();
        assert!(!s.drawn(&id).unwrap().1);
        (s.sims["s1"].duration, s.times[&id])
    };
    let want = simulated(false);
    assert_eq!(simulated(true), want);
}

/// A new project keeps its results from its first calculation on.
#[test]
fn a_new_project_keeps_its_results() {
    let dir = block("lock_new_results").parent().unwrap().to_owned();
    let file = dir.join("new.fluut");
    // Left there by another project of that name.
    let cache = fluut_core::cache::DiskCache::for_project(&file);
    cache
        .put_index(&[("t1".to_owned(), "sha256:01".to_owned())].into())
        .unwrap();
    let mut j = Jobs::start_with(|| {}, true);
    j.new_project(
        file,
        fluut_model::project::DisplayUnit::Mm,
        "fluut/generic-3axis-router@1",
    );
    assert!(
        matches!(j.wait(), Some(Outcome::Created { .. })),
        "{:?}",
        j.last
    );
    assert!(cache.index().is_empty());
    j.add_setup(fluut_model::project::SetupKind::ThreeAxis, None);
    j.wait();
    j.add_toolpath("s1", fluut_model::ToolpathTypeId::ManualNc);
    assert!(matches!(
        j.wait(),
        Some(Outcome::ToolpathAdded { ref id, .. }) if id == "t1"
    ));
    j.calculate(CalcTargets::All);
    assert_eq!(
        j.wait(),
        Some(Outcome::Calculated { count: 1 }),
        "{:?}",
        j.snapshot.clone().unwrap().diagnostics("t1")
    );
    assert!(cache.has(&cache.index()["t1"]));
}

#[test]
fn a_second_window_is_asked_and_opens_read_only() {
    let file = block("lock_second");
    // The first window, with an unsaved change in its journal.
    let mut first = Jobs::start_with(|| {}, true);
    first.open(file.clone());
    first.wait();
    first.calculate(CalcTargets::All);
    first.wait();
    let journal = fluut_model::journal::journal_path(&file);

    let mut h = persisting();
    h.step();
    open(&mut h, file.clone());
    h.get_by_label("Project in use");
    // The question names who has it; the status bar says it too.
    let pid = format!("(process {})", std::process::id());
    h.get_by_label_contains(&pid);
    assert_eq!(
        h.query_all_by_label_contains("block.fluut is open in another FluutCAM")
            .count(),
        2
    );
    assert!(h.query_by_label("Take over").is_none());
    assert!(h.query_by_label("Recover unsaved changes?").is_none());
    assert!(app(&mut h).jobs.snapshot.is_none());
    assert!(matches!(
        app(&mut h).jobs.last,
        Some((JobKind::Open, Outcome::LockOffered(_)))
    ));
    h.get_all_by_label("Open read-only").last().unwrap().click();
    h.run_steps(2);
    settle(&mut h);
    let s = snapshot(&mut h);
    assert!(s.read_only);
    h.get_by_label("block.fluut (read-only)");
    // The first window's results are there.
    assert!(ids(&s).iter().all(|id| s.paths.contains_key(id)));
    // Save asks where: the file is the other window's.
    scripted(&mut h).answer(DialogKind::SaveAs, file.with_file_name("mine.fluut"));
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::S);
    settle(&mut h);
    let asked = app(&mut h).dialogs.asked().to_vec();
    assert!(
        asked.iter().any(|a| a.kind == DialogKind::SaveAs),
        "{asked:?}"
    );
    let s = snapshot(&mut h);
    assert!(!s.read_only);
    assert_eq!(s.path, file.with_file_name("mine.fluut"));
    assert!(lock_path(&file.with_file_name("mine.fluut")).is_file());
    // The first window still holds its own project and journal.
    assert!(lock_path(&file).is_file());
    assert!(journal.is_file());
    drop(h);
    assert!(!lock_path(&file.with_file_name("mine.fluut")).exists());
}

#[test]
fn cancel_opens_nothing_and_a_read_only_close_keeps_the_owners_journal() {
    let file = block("lock_cancel");
    let mut first = Jobs::start_with(|| {}, true);
    first.open(file.clone());
    first.wait();
    first.add_setup(fluut_model::project::SetupKind::ThreeAxis, None);
    first.wait();
    let journal = fluut_model::journal::journal_path(&file);
    assert_eq!(fluut_core::Session::pending_recovery(&file), Some(1));

    let mut h = persisting();
    h.step();
    open(&mut h, file.clone());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(h.query_by_label("Project in use").is_none());
    assert!(app(&mut h).jobs.snapshot.is_none());
    // O opens read-only; closing that window leaves the owner's journal.
    open(&mut h, file.clone());
    h.key_press(egui::Key::O);
    h.run_steps(2);
    settle(&mut h);
    assert!(snapshot(&mut h).read_only);
    h.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    h.run_steps(2);
    drop(h);
    assert!(journal.is_file());
    assert_eq!(fluut_core::Session::pending_recovery(&file), Some(1));
    assert!(lock_path(&file).is_file(), "still the first window's");
}

#[test]
fn a_lock_left_by_a_crash_is_taken_over_without_asking() {
    let file = block("lock_stale");
    // A lock whose owner has gone: its file stays, its OS lock does not.
    let l = ProjectLock::acquire(&file, false).unwrap();
    let text = std::fs::read_to_string(lock_path(&file)).unwrap();
    drop(l);
    std::fs::write(lock_path(&file), &text).unwrap();
    let mut j = Jobs::start_with(|| {}, true);
    j.open_locked(file.clone(), Recovery::Ask, LockChoice::Normal);
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));
    assert!(!j.snapshot.clone().unwrap().read_only);
    let now = std::fs::read_to_string(lock_path(&file)).unwrap();
    assert_ne!(now, text);
}

#[test]
fn a_new_project_over_a_file_in_use_is_refused() {
    let file = block("lock_new");
    let _held = ProjectLock::acquire(&file, false).unwrap();
    let before = std::fs::read(&file).unwrap();
    let mut j = Jobs::start_with(|| {}, true);
    j.new_project(
        file.clone(),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    match j.wait() {
        Some(Outcome::Failed(d)) => assert_eq!(d[0].code, "model.project.locked"),
        o => panic!("{o:?}"),
    }
    assert_eq!(std::fs::read(&file).unwrap(), before);
}

/// The questions at a start after a crash, one at a time: the crash
/// report, then who has the project open (or what to recover).
#[test]
fn the_crash_report_comes_first_then_one_question() {
    use fluut_core::crash::native::NativeCrash;
    use fluut_core::crash::{Crash, format_report, write_report_for};
    let file = block("lock_crash_order");
    let shown = |h: &Harness<'static, State>| {
        [
            "FluutCAM stopped unexpectedly",
            "Recover unsaved changes?",
            "Project in use",
        ]
        .map(|l| h.query_by_label(l).is_some())
    };
    // An unsaved change in the journal, and the project in use.
    let mut first = Jobs::start_with(|| {}, true);
    first.open(file.clone());
    first.wait();
    first.add_setup(fluut_model::project::SetupKind::ThreeAxis, None);
    first.wait();
    let report = |dir: &Path| {
        let crash = Crash::Native(NativeCrash {
            kind: "abort",
            status: "test".into(),
        });
        let text = format_report("fluutcam", 1, &crash, None);
        write_report_for(dir, 1, 2, &text).unwrap();
    };
    let start = |dir: &Path| {
        let mut h = persisting();
        h.step();
        app(&mut h).ui.crash = crate::vm::crash::CrashDialog::load(dir);
        app(&mut h).jobs.open(file.clone());
        settle(&mut h);
        h.run_steps(2);
        h
    };
    let crashes = temp("lock_crash_folder");
    report(&crashes);
    let mut h = start(&crashes);
    assert_eq!(shown(&h), [true, false, false]);
    // Esc answers the crash report only.
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert_eq!(shown(&h), [false, false, true]);
    assert!(app(&mut h).jobs.locked.is_some());
    drop(h);
    // The owner ends without closing the project: its journal stays, so
    // what to recover is asked instead.
    drop(first);
    report(&crashes);
    let mut h = start(&crashes);
    assert_eq!(shown(&h), [true, false, false]);
    h.get_by_label("Dismiss").click();
    h.run_steps(3);
    assert_eq!(shown(&h), [false, true, false]);
}
