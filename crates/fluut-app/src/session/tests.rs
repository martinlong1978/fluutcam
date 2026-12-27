// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::change;
use crate::jobs::{CalcTargets, Edit, Jobs, Outcome};
use crate::vm::Selection;
use crate::vm::pick::{PickMode, SetupPick, remove_edit, selected};
use fluut_model::project::Fixture;
use fluut_model::{Num, PValue, Sel, ToolpathTypeId};

/// Puts the project file `file` on a machine of its folder that extends the
/// generic 3-axis router and changes tools by `style` (#80, #95), as a post
/// without M6 (Grbl) needs.
pub(crate) fn on_machine(file: &Path, style: &str) {
    let d = file.parent().unwrap();
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/test.machine.toml"),
        format!(
            "format = 'fluut.machine/1'\nid = 'test/router'\nversion = '1.0'\n\
             extends = 'fluut/generic-3axis-router@1'\n[tool_changer]\nstyle = '{style}'\n"
        ),
    )
    .unwrap();
    let text = std::fs::read_to_string(file).unwrap().replacen(
        "machine = \"fluut/generic-3axis-router@1\"",
        "machine = \"test/router@1\"",
        1,
    );
    std::fs::write(file, text).unwrap();
}

pub(crate) fn project(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(name)
        .join(format!("{name}.fluut"))
}

pub(crate) fn opened(name: &str) -> Jobs {
    let mut j = Jobs::start(|| {});
    j.open(project(name));
    let out = j.wait();
    assert_eq!(
        out,
        Some(Outcome::Opened {
            file: format!("{name}.fluut")
        })
    );
    j
}

#[test]
fn open_gives_a_snapshot_with_scenes() {
    let j = opened("boss");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.name, "Boss");
    assert_eq!(s.status("t1"), ToolpathStatus::NotCalculated);
    let scene = &s.scenes["s1"];
    // Every face of the boss body has triangles.
    assert!(!scene.faces.is_empty());
    for i in 0..scene.faces.len() as u32 {
        assert!(
            scene.mesh.face.contains(&i),
            "face {} has no triangles",
            scene.faces[i as usize]
        );
    }
    assert!(scene.edges.segment_count() > 0);
    assert!(scene.stock.is_some());
    assert!(s.paths.is_empty());
}

#[test]
fn open_of_a_missing_file_fails() {
    let mut j = Jobs::start(|| {});
    j.open(PathBuf::from("/no/such/project.fluut"));
    match j.wait() {
        Some(Outcome::Failed(d)) => assert_eq!(d[0].code, "model.project.load"),
        o => panic!("{o:?}"),
    }
    assert!(j.snapshot.is_none());
}

#[test]
fn calculate_reports_progress_in_order() {
    let mut j = opened("block");
    j.calculate(CalcTargets::All);
    let progress = j.running.as_ref().unwrap().cx.progress.clone();
    let mut steps = Vec::new();
    while j.running.is_some() {
        assert!(j.wait_event());
        if let Some(t) = j.running.as_ref().and_then(|r| r.toolpath.clone())
            && steps.last() != Some(&t)
        {
            steps.push(t);
        }
    }
    assert_eq!(j.last.clone().unwrap().1, Outcome::Calculated { count: 3 });
    assert_eq!(steps, ["t1", "t2", "t3"]);
    assert_eq!(progress.get(), (3, 3));
    let s = j.snapshot.clone().unwrap();
    for t in ["t1", "t2", "t3"] {
        assert!(
            matches!(s.status(t), ToolpathStatus::Done | ToolpathStatus::Warning),
            "{t}: {:?}",
            s.status(t)
        );
        assert!(s.paths[t].lines.segment_count() > 0);
    }
    // The cut-out goes below the stock: a warning on t3 (CLI golden test).
    assert!(
        s.diagnostics("t3")
            .iter()
            .any(|d| d.code == "param.heights.below_stock")
    );
}

#[test]
fn cancel_stops_between_toolpaths() {
    let mut j = opened("block");
    let done = |j: &Jobs| {
        let s = j.snapshot.clone().unwrap();
        ["t1", "t2", "t3"]
            .iter()
            .filter(|t| s.status(t) != ToolpathStatus::NotCalculated)
            .count()
    };
    // Cancelled at once: the worker stops at its first check, before the
    // first or the second toolpath.
    j.calculate(CalcTargets::All);
    j.cancel();
    assert_eq!(j.wait(), Some(Outcome::Cancelled));
    assert!(done(&j) <= 1, "{}", done(&j));
    // Cancelled during the first toolpath: the rest do not run.
    j.calculate(CalcTargets::All);
    while j.running.as_ref().is_some_and(|r| r.toolpath.is_none()) {
        assert!(j.wait_event());
    }
    j.cancel();
    assert_eq!(j.wait(), Some(Outcome::Cancelled));
    assert!(done(&j) < 3, "{}", done(&j));
}

#[test]
fn an_r_edit_makes_the_toolpath_stale() {
    let mut j = opened("boss");
    j.calculate(CalcTargets::Toolpaths(vec!["t1".into()]));
    assert_eq!(j.wait(), Some(Outcome::Calculated { count: 1 }));
    assert_eq!(
        j.snapshot.as_ref().unwrap().status("t1"),
        ToolpathStatus::Done
    );
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "passes.step_down".into(),
        value: Some(PValue::Num(Num::float(3.0))),
    });
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.edit_error, None);
    assert_eq!(s.status("t1"), ToolpathStatus::Stale);
    assert!(!s.paths.contains_key("t1"));
    // Drawn from the old result, dimmed (S 08 §8.6), with no time.
    assert!(s.drawn("t1").unwrap().1);
    assert!(!s.stats.contains_key("t1") && !s.times.contains_key("t1"));
    // A P field (feed) keeps the result (D15 §1.8).
    j.calculate(CalcTargets::All);
    j.wait();
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "tool_params.feed.cut".into(),
        value: Some(PValue::Num(Num::float(900.0))),
    });
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.status("t1"), ToolpathStatus::Done);
    assert!(!s.drawn("t1").unwrap().1);
    assert!(s.stale_paths.is_empty());
}

#[test]
fn a_bad_edit_is_reported() {
    let mut j = opened("boss");
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "passes.no_such_field".into(),
        value: None,
    });
    let s = j.wait_snapshot().unwrap();
    assert!(s.edit_error.is_some());
}

#[test]
fn an_error_shows_under_its_field() {
    let mut j = opened("boss");
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "passes.step_down".into(),
        value: Some(PValue::Num(Num::float(-1.0))),
    });
    let s = j.wait_snapshot().unwrap();
    assert_eq!(s.status("t1"), ToolpathStatus::Error);
    assert!(
        s.diagnostics("t1")
            .iter()
            .any(|d| d.is_error() && d.field.as_deref() == Some("passes.step_down")),
        "{:?}",
        s.diagnostics("t1")
    );
}

#[test]
fn the_clock_gives_a_date_and_a_time() {
    let (d, t) = now_utc();
    assert_eq!((d.len(), t.len()), (10, 8));
}

#[test]
fn simulate_then_scrub_through_the_worker() {
    use crate::vm::playback::{Playback, PlaybackVm, StockColour};
    let mut j = opened("boss");
    j.simulate("s1");
    assert_eq!(j.wait(), Some(Outcome::Simulated { findings: 0 }));
    let s = j.snapshot.clone().unwrap();
    // Calculated on the way, with its time estimate.
    assert_eq!(s.status("t1"), ToolpathStatus::Done);
    let v = s.sims["s1"].clone();
    assert!((v.duration - s.times["t1"]).abs() < 1e-9 && v.duration > 0.0);
    // The final stock arrives as a frame.
    while j.frame.is_none() {
        assert!(j.wait_event());
    }
    let end = j.frame.clone().unwrap();
    let full = end.volume();
    // Scrubbing to the start gives the uncut stock: more material.
    j.scrub("s1", 0.0);
    while j.scrubbing > 0 {
        assert!(j.wait_event());
    }
    let start = j.frame.clone().unwrap();
    assert_eq!(start.t, 0.0);
    assert!(start.volume() > full + 100.0);
    // The playback view model over this simulation.
    let mut p = Playback::default();
    p.reset("s1", v.duration);
    let vm = PlaybackVm::new(&v, &p, StockColour::Plain);
    assert_eq!(vm.clips.len(), 1);
    assert!(vm.clips[0].current && vm.clips[0].to == 1.0);
    assert!(vm.findings.is_empty());
    assert_eq!(vm.play_label, "Play");
    p.toggle(v.duration);
    assert_eq!(
        PlaybackVm::new(&v, &p, StockColour::Plain).play_label,
        "Pause"
    );
    // An edit of the toolpath makes the simulation stale.
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "passes.step_down".into(),
        value: Some(PValue::Num(Num::float(3.0))),
    });
    assert!(j.wait_snapshot().unwrap().sims.is_empty());
}

/// Scrubs to `t` and waits for the frame.
fn frame_at(j: &mut Jobs, setup: &str, t: f64) -> Arc<Frame> {
    j.scrub(setup, t);
    while j.scrubbing > 0 {
        assert!(j.wait_event());
    }
    j.frame.clone().unwrap()
}

#[test]
fn step_controls_and_incremental_frames() {
    use crate::vm::playback::{Playback, PlaybackVm, StockColour};
    use fluut_core::fluut_sim::Step;
    let mut j = opened("block");
    j.simulate("s1");
    assert!(matches!(j.wait(), Some(Outcome::Simulated { .. })));
    let s = j.snapshot.clone().unwrap();
    let v = s.sims["s1"].clone();
    let k = v.clips.len();
    assert!(k >= 2);
    let mut p = Playback::default();
    p.reset("s1", v.duration);
    // At the end: back only.
    let vm = PlaybackVm::new(&v, &p, StockColour::Plain);
    assert!(vm.can_back && !vm.can_forward);
    assert!(vm.legend.is_empty());
    // Back one toolpath at a time: the clips' ends, then the start.
    p.toggle(v.duration);
    p.seek(v.duration, v.duration);
    for i in (0..k - 1).rev() {
        p.step(&v, Step::Toolpath, false);
        assert!(!p.playing);
        assert_eq!(p.t, v.clips[i].end);
    }
    p.step(&v, Step::Toolpath, false);
    assert_eq!(p.t, 0.0);
    let vm = PlaybackVm::new(&v, &p, StockColour::Plain);
    assert!(!vm.can_back && vm.can_forward);
    // Moves are shorter than passes, passes than toolpaths.
    p.step(&v, Step::Move, true);
    let one_move = p.t;
    p.seek(0.0, v.duration);
    p.step(&v, Step::Pass, true);
    let one_pass = p.t;
    assert!(0.0 < one_move && one_move <= one_pass && one_pass <= v.clips[0].end);
    p.step(&v, Step::Move, false);
    assert!(p.t < one_pass);
    // The frames: the whole stock first, then a step forward by one move
    // rebuilds only some blocks and shares the rest.
    let a = frame_at(&mut j, "s1", 0.0);
    let n = a.blocks.as_ref().unwrap().len();
    let mid = 0.5 * (v.clips[1].start + v.clips[1].end);
    let b = frame_at(&mut j, "s1", mid);
    let after = v.step(mid, Step::Move, true);
    let c = frame_at(&mut j, "s1", after);
    assert!(c.rebuilt < n, "{} of {n}", c.rebuilt);
    let shared = b
        .blocks
        .as_ref()
        .unwrap()
        .iter()
        .zip(c.blocks.as_ref().unwrap())
        .filter(|(x, y)| Arc::ptr_eq(x, y))
        .count();
    assert_eq!(shared + c.rebuilt, n);
    assert!(c.volume() <= b.volume() + 1e-6 && b.volume() < a.volume());
    // The legends.
    assert!(v.has_part());
    let vm = PlaybackVm::new(&v, &p, StockColour::Rest);
    let labels: Vec<&str> = vm.legend.iter().map(|l| l.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Above tolerance",
            "Within tolerance",
            "Gouge",
            "No part below"
        ]
    );
    let vm = PlaybackVm::new(&v, &p, StockColour::Toolpath);
    assert_eq!(vm.legend.len(), k + 1);
    assert_eq!(vm.legend[k].label, "Not cut");
    assert_ne!(vm.legend[0].colour, vm.legend[1].colour);
}

// --- Project operations (plan 2026-11-04-app-project-ops) -----------------

use crate::jobs::Created;
use fluut_model::project::{DisplayUnit, SetupKind};

pub(crate) fn temp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("fluut-app-ops-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn boss_step() -> PathBuf {
    project("boss").with_file_name("boss.step")
}

/// A new project with the boss model imported.
fn fresh(name: &str) -> (Jobs, PathBuf) {
    let d = temp(name);
    let mut j = Jobs::start(|| {});
    j.new_project(
        d.join("np"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    assert_eq!(
        j.wait(),
        Some(Outcome::Created {
            file: "np.fluut".into()
        })
    );
    j.import_model(boss_step());
    assert_eq!(
        j.wait(),
        Some(Outcome::Imported {
            file: "boss.step".into(),
            bodies: 1
        })
    );
    (j, d)
}

#[test]
fn new_import_setup_toolpath_calculate_post_save() {
    let (mut j, d) = fresh("e2e");
    // The model shows before any Setup exists.
    let s = j.snapshot.clone().unwrap();
    assert!(s.dirty && s.can_undo && !s.can_redo);
    assert!(!s.scenes[MODEL_SCENE].faces.is_empty());
    assert_eq!(s.project.name, "np");
    j.add_setup(SetupKind::ThreeAxis, None);
    assert!(matches!(j.wait(), Some(Outcome::SetupAdded { .. })));
    assert_eq!(j.created.take(), Some(Created::Setup("s1".into())));
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.setups[0].name, "Setup 1");
    assert!(s.scenes["s1"].stock.is_some());
    assert!(!s.scenes.contains_key(MODEL_SCENE));
    j.add_toolpath("s1", ToolpathTypeId::Parallel);
    assert!(matches!(j.wait(), Some(Outcome::ToolpathAdded { .. })));
    assert_eq!(j.created.take(), Some(Created::Toolpath("t1".into())));
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.toolpath("t1").unwrap().1.name, "Parallel 1");
    assert_eq!(s.status("t1"), ToolpathStatus::NotCalculated);
    assert!(
        s.diagnostics("t1").iter().all(|x| !x.is_error()),
        "{:?}",
        s.diagnostics("t1")
    );
    j.calculate(CalcTargets::All);
    assert_eq!(j.wait(), Some(Outcome::Calculated { count: 1 }));
    let out = d.join("np.ngc");
    j.post(crate::jobs::PostRequest {
        post: Some("fluut/linuxcnc".into()),
        output: Some(out.clone()),
        date: "2026-11-04".into(),
        time: "12:00:00".into(),
    });
    assert!(matches!(j.wait(), Some(Outcome::Posted { .. })));
    assert!(std::fs::read_to_string(&out).unwrap().contains("G1"));
    // Save; reopen; the file is the same bytes.
    j.save();
    assert_eq!(
        j.wait(),
        Some(Outcome::Saved {
            file: "np.fluut".into()
        })
    );
    assert!(!j.snapshot.as_ref().unwrap().dirty);
    let first = std::fs::read(d.join("np.fluut")).unwrap();
    let mut k = Jobs::start(|| {});
    k.open(d.join("np.fluut"));
    k.wait();
    assert_eq!(
        k.snapshot.as_ref().unwrap().project,
        j.snapshot.as_ref().unwrap().project
    );
    k.save();
    k.wait();
    assert_eq!(std::fs::read(d.join("np.fluut")).unwrap(), first);
}

#[test]
fn undo_restores_each_snapshot() {
    let (mut j, _d) = fresh("undo");
    let mut projects = vec![j.snapshot.as_ref().unwrap().project.clone()];
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    projects.push(j.snapshot.as_ref().unwrap().project.clone());
    j.add_toolpath("s1", ToolpathTypeId::Pocket3d);
    j.wait();
    projects.push(j.snapshot.as_ref().unwrap().project.clone());
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "passes.step_down".into(),
        value: Some(PValue::Num(Num::float(2.0))),
    });
    j.wait_snapshot();
    assert!(j.snapshot.as_ref().unwrap().can_undo);
    j.undo();
    assert!(matches!(j.wait(), Some(Outcome::Undone { .. })));
    assert_eq!(j.snapshot.as_ref().unwrap().project, projects[2]);
    for i in [1, 0] {
        j.undo();
        assert!(matches!(j.wait(), Some(Outcome::Undone { .. })));
        let s = j.snapshot.clone().unwrap();
        assert_eq!(s.project, projects[i], "undo to {i}");
    }
    // Undone to the empty project: the model still shows (import is the
    // step before; two more undo it).
    j.undo();
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert!(s.project.geometry.is_empty() && !s.scenes.contains_key(MODEL_SCENE));
    assert!(!s.can_undo && s.can_redo && !s.dirty);
    // Redo brings the model back.
    j.redo();
    assert!(matches!(j.wait(), Some(Outcome::Redone { .. })));
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.geometry.len(), 1);
    assert!(s.scenes.contains_key(MODEL_SCENE) && s.dirty);
    // Nothing more to undo: ignored.
    let (mut e, _d2) = {
        let d = temp("undo-empty");
        let mut e = Jobs::start(|| {});
        e.new_project(
            d.join("x.fluut"),
            DisplayUnit::Inch,
            fluut_core::ops::MACHINE_THREE_AXIS,
        );
        e.wait();
        (e, d)
    };
    e.undo();
    assert!(!e.is_busy());
    assert_eq!(
        e.snapshot.as_ref().unwrap().project.units,
        DisplayUnit::Inch
    );
}

/// The unit that is taken for a STEP file without one is said at the Setup too
/// (#191).
#[test]
fn a_setup_says_that_its_model_has_no_unit() {
    use crate::vm::inspector::InspectorVm;
    let (mut j, _) = fresh("nounit");
    let path = j.snapshot.as_ref().unwrap().path.clone();
    let text = std::fs::read_to_string(boss_step()).unwrap();
    let units = "GLOBAL_UNIT_ASSIGNED_CONTEXT((#9003,#9004))";
    assert!(text.contains(units));
    let shown = |j: &Jobs| {
        let s = j.snapshot.as_ref().unwrap();
        let id = s.project.setups[0].id.clone();
        match InspectorVm::new(Some(s), &Selection::Setup(id), "fluut/linuxcnc") {
            InspectorVm::Setup(v) => (v.diagnostics.iter())
                .filter(|d| d.code == "setup.geometry.unit_assumed")
                .count(),
            other => panic!("{other:?}"),
        }
    };
    j.add_setup(SetupKind::ThreeAxis, None);
    assert!(matches!(j.wait(), Some(Outcome::SetupAdded { .. })));
    assert_eq!(shown(&j), 0);
    j.save();
    assert!(matches!(j.wait(), Some(Outcome::Saved { .. })));
    std::fs::write(
        path.with_file_name("boss.step"),
        text.replace(units, "GLOBAL_UNIT_ASSIGNED_CONTEXT((#9004))"),
    )
    .unwrap();
    drop(j);
    let mut j = Jobs::start(|| {});
    j.open(path);
    assert!(matches!(j.wait(), Some(Outcome::Opened { .. })));
    assert_eq!(shown(&j), 1);
}

#[test]
fn a_bad_import_is_a_diagnostic() {
    let (mut j, d) = fresh("badimport");
    let rev = j.snapshot.as_ref().unwrap().revision;
    let bad = d.join("bad.step");
    std::fs::write(&bad, "not a step file").unwrap();
    j.import_model(bad);
    match j.wait() {
        Some(Outcome::Failed(x)) => assert_eq!(x[0].code, "model.geometry.step"),
        o => panic!("{o:?}"),
    }
    j.import_model(d.join("missing.step"));
    match j.wait() {
        Some(Outcome::Failed(x)) => assert_eq!(x[0].code, "model.import.read"),
        o => panic!("{o:?}"),
    }
    assert_eq!(j.snapshot.as_ref().unwrap().revision, rev);
    assert_eq!(j.snapshot.as_ref().unwrap().project.geometry.len(), 1);
}

#[test]
fn setup_and_toolpath_names_count_up() {
    let (mut j, _d) = fresh("names");
    for _ in 0..2 {
        j.add_setup(SetupKind::ThreeAxis, None);
        j.wait();
    }
    j.add_setup(SetupKind::ThreeAxis, Some("s2"));
    j.wait();
    for _ in 0..2 {
        j.add_toolpath("s1", ToolpathTypeId::Contour2d);
        j.wait();
    }
    let s = j.snapshot.clone().unwrap();
    let names: Vec<_> = s.project.setups.iter().map(|x| x.name.as_str()).collect();
    assert_eq!(names, ["Setup 1", "Setup 2", "Setup 3"]);
    assert_eq!(s.project.setups[2].based_on.as_deref(), Some("s2"));
    let t: Vec<_> = s.project.setups[0]
        .toolpaths
        .iter()
        .map(|x| x.name.as_str())
        .collect();
    assert_eq!(t, ["2D contour 1", "2D contour 2"]);
    // A 2-D toolpath has no drive selection: the inspector's message.
    assert!(
        s.diagnostics("t1")
            .iter()
            .any(|x| x.code == "param.geometry.drive.empty")
    );
}

#[test]
fn save_as_changes_the_file() {
    let (mut j, d) = fresh("saveas");
    let to = d.join("other");
    std::fs::create_dir_all(&to).unwrap();
    j.save_as(to.join("copy.fluut"));
    assert_eq!(
        j.wait(),
        Some(Outcome::Saved {
            file: "copy.fluut".into()
        })
    );
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.file_name(), "copy.fluut");
    assert!(!s.dirty && to.join("boss.step").is_file());
}

/// Rotary toolpath types validate against the Setup's kind, not against a
/// default of three_axis.
#[test]
fn rotary_toolpaths_in_a_rotary_setup_have_no_kind_error() {
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    for t in ["t1", "t2", "t3", "t4"] {
        assert!(
            s.diagnostics(t)
                .iter()
                .all(|d| d.code != "param.type.setup_kind"),
            "{t}: {:?}",
            s.diagnostics(t)
        );
    }
}

/// A new project in `<tmp>/cam` that links `<tmp>/design/block.craftx`
/// (revision 1), with a pocket toolpath `t1` on the floor (`F2:floor`).
pub(crate) fn linked(name: &str) -> (Jobs, PathBuf) {
    let d = temp(name);
    std::fs::create_dir_all(d.join("design")).unwrap();
    std::fs::create_dir_all(d.join("cam")).unwrap();
    std::fs::write(d.join("design/block.craftx"), crate::craftx::rev1().bytes()).unwrap();
    let mut j = Jobs::start(|| {});
    j.new_project(
        d.join("cam/p"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    assert!(matches!(j.wait(), Some(Outcome::Created { .. })));
    j.import_model(d.join("design/block.craftx"));
    assert!(
        matches!(j.wait(), Some(Outcome::Imported { .. })),
        "{:?}",
        j.last
    );
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    j.add_toolpath("s1", ToolpathTypeId::Pocket2d);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let body = s.project.geometry[0].bodies[0].id.clone();
    let stem = body.strip_prefix("b-").unwrap().to_owned();
    j.edit(Edit::Model(fluut_model::edit::Edit::set_toolpath_field(
        "t1",
        "geometry.drive_faces",
        Some(&format!("[{{ face = \"f-{stem}.10\" }}]")),
    )));
    j.wait_snapshot();
    (j, d)
}

/// Revision 7 of the block: the floor's feature was replaced, so its name
/// is gone.
pub(crate) fn floor_gone() -> crate::craftx::Craftx {
    let mut c = crate::craftx::rev1();
    c.revision = 7;
    c.faces[10].name = "F9:floor".into();
    c
}

#[test]
fn a_linked_model_is_shown_with_its_link_and_updated_with_a_report() {
    let (mut j, d) = linked("linked-update");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.geometry[0].path, "../design/block.craftx");
    let l = &s.links[0];
    assert_eq!((l.source.as_str(), l.revision.as_str()), ("g1", "1"));
    assert_eq!(l.params[0].0, "wall");
    assert!(l.saved.is_some());
    assert_eq!(s.linked_files.len(), 1);
    assert!(s.broken.is_empty());
    // The design changes: the update finds the floor by name.
    std::fs::write(d.join("design/block.craftx"), crate::craftx::hole().bytes()).unwrap();
    j.update(vec!["g1".into()], None);
    let Some(Outcome::Updated { reports }) = j.wait() else {
        panic!("{:?}", j.last);
    };
    assert_eq!(
        reports[0].picks[0].outcome,
        fluut_core::names::Outcome::Exact
    );
    assert_eq!(j.updated.take().unwrap(), reports);
    assert_eq!(j.snapshot.as_ref().unwrap().links[0].revision, "2");
    // Then it loses the floor: the toolpath is broken, with its error.
    std::fs::write(d.join("design/block.craftx"), floor_gone().bytes()).unwrap();
    j.update(vec!["g1".into()], None);
    let Some(Outcome::Updated { reports }) = j.wait() else {
        panic!("{:?}", j.last);
    };
    assert_eq!(reports[0].broken(), ["t1"]);
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.status("t1"), ToolpathStatus::Broken);
    assert_eq!(s.broken["t1"][0].name, "F2:floor");
    // Never calculated: nothing to show.
    assert!(s.drawn("t1").is_none());
    assert!(
        s.diagnostics("t1")
            .iter()
            .any(|x| x.code == "model.pick.missing" && x.is_error())
    );
    // Calculating refuses it.
    j.calculate(CalcTargets::All);
    assert_eq!(j.wait(), Some(Outcome::Calculated { count: 0 }));
    assert_eq!(
        j.snapshot.as_ref().unwrap().status("t1"),
        ToolpathStatus::Broken
    );
}

#[test]
fn reading_a_linked_file_tells_which_source_links_its_design() {
    let (mut j, d) = linked("linked-read");
    std::fs::write(d.join("sent.craftx"), crate::craftx::hole().bytes()).unwrap();
    j.read_link(d.join("sent.craftx"));
    let Some(Outcome::LinkRead(l)) = j.wait() else {
        panic!("{:?}", j.last);
    };
    assert_eq!(l.linked.as_deref(), Some("g1"));
    assert_eq!(l.revision, "2");
    assert_eq!(j.link_read.take(), Some(l));
    // Updating from that file relinks the source to it.
    j.update(vec!["g1".into()], Some(d.join("sent.craftx")));
    assert!(matches!(j.wait(), Some(Outcome::Updated { .. })));
    assert_eq!(
        j.snapshot.as_ref().unwrap().project.geometry[0].path,
        "../sent.craftx"
    );
    // A file that is not a craft exchange file fails, by name.
    std::fs::write(d.join("bad.craftx"), b"not a zip").unwrap();
    j.read_link(d.join("bad.craftx"));
    let Some(Outcome::Failed(e)) = j.wait() else {
        panic!("{:?}", j.last);
    };
    assert!(e[0].code.starts_with("import.craftx."), "{e:?}");
}

/// Simulate moves one bar through every step (#32): the toolpaths, the
/// simulation, then the mesh of the final stock, and ends full, with the
/// final stock sent before the job ends.
#[test]
fn simulate_reports_every_step_and_ends_full() {
    let mut j = opened("block");
    j.simulate("s1");
    let progress = j.running.as_ref().unwrap().cx.progress.clone();
    let mut frame_before_end = false;
    while j.running.is_some() {
        assert!(j.wait_event());
        if j.running.is_some() && j.frame.is_some() {
            frame_before_end = true;
        }
    }
    assert!(matches!(
        j.last.clone().unwrap().1,
        Outcome::Simulated { .. }
    ));
    assert!(frame_before_end);
    // Three toolpaths, the simulation, the stock.
    let (done, total) = progress.get();
    assert_eq!((done, total), (4, 5));
    assert_eq!(progress.fraction(), 1.0);
}

/// A cancel while the final stock is meshed ends the job (#32: the job
/// sat at 100% and Cancel did nothing). No player is kept; the next scrub
/// builds one.
#[test]
fn cancel_while_meshing_the_final_stock_ends_the_job() {
    let (tx, rx) = channel();
    let mut w = Worker {
        tx,
        wake: Box::new(|| {}),
        state: None,
        last: None,
        revision: 0,
        edits: 0,
        persist: false,
        user_dir: None,
        clock: std::time::Instant::now(),
    };
    let cx = |id| JobCx {
        id,
        cancel: crate::jobs::CancelToken::default(),
        progress: Arc::new(crate::jobs::Progress::default()),
    };
    w.run(Request::Open(
        cx(1),
        project("block"),
        crate::jobs::Recovery::Ask,
        crate::jobs::LockChoice::Normal,
    ));
    let ok = cx(2);
    w.run(Request::Calculate(ok.clone(), CalcTargets::All));
    let st = w.state.as_mut().unwrap();
    let settings = st.sim_settings;
    st.session
        .simulate("s1", &settings, &fluut_core::fluut_sim::Quiet)
        .unwrap();
    w.snapshot();
    let stop = cx(3);
    stop.cancel.cancel();
    assert!(w.final_frame(&stop, "s1").is_err());
    assert!(w.state.as_ref().unwrap().players.is_empty());
    let frames = |rx: &Receiver<Event>| {
        rx.try_iter()
            .filter(|e| matches!(e, Event::Frame(_)))
            .count()
    };
    assert_eq!(frames(&rx), 0);
    // Not cancelled: the frame of the whole stock.
    w.final_frame(&ok, "s1").unwrap();
    assert_eq!(frames(&rx), 1);
    assert!(w.state.as_ref().unwrap().players.contains_key("s1"));
}

/// The shape of the tester's project (#32, #45): an indexed Setup based on
/// a rotary one. The rotary Setup simulates first, and the indexed one
/// starts from its result; both final stocks arrive.
#[test]
fn an_indexed_setup_based_on_a_rotary_one_simulates() {
    let mut j = opened("shaft");
    j.add_setup(SetupKind::Indexed, Some("s1"));
    assert!(matches!(j.wait(), Some(Outcome::SetupAdded { .. })));
    let id = match j.created.take() {
        Some(crate::jobs::Created::Setup(id)) => id,
        other => panic!("{other:?}"),
    };
    j.add_toolpath(&id, ToolpathTypeId::Parallel);
    assert!(matches!(j.wait(), Some(Outcome::ToolpathAdded { .. })));
    j.frame = None;
    j.simulate(&id);
    match j.wait() {
        Some(Outcome::Simulated { .. }) => {}
        other => panic!("{other:?}"),
    }
    let f = j.frame.clone().expect("the final stock");
    assert_eq!(f.setup, id);
    assert!(f.volume() > 0.0);
    let s = j.snapshot.clone().unwrap();
    assert!(s.sims.contains_key(&id));
    // Carried on from the rotary Setup, not from its full stock.
    let child = &s.sims[&id];
    assert!(
        child
            .result
            .diagnostics
            .iter()
            .all(|d| d.code != "sim.stock.full"),
        "{:?}",
        child.result.diagnostics
    );
    // The rotary Setup itself: simulated round its axis, the tool played
    // back in the part's frame, the stock painted by its rest.
    j.frame = None;
    j.simulate("s1");
    match j.wait() {
        Some(Outcome::Simulated { .. }) => {}
        other => panic!("{other:?}"),
    }
    let f = j.frame.clone().expect("the rotary Setup's final stock");
    assert_eq!(f.setup, "s1");
    assert!(f.volume() > 0.0);
    // The tool on the wrapped drawing and on the Machine axes drawing: the
    // same X and distance from the axis, turned by A.
    let (p, m) = (f.tool.unwrap(), f.tool_machine.unwrap());
    let r = |v: [f32; 3]| (v[1] * v[1] + v[2] * v[2]).sqrt();
    assert!(
        (p[0] - m[0]).abs() < 1e-4 && (r(p) - r(m)).abs() < 1e-3,
        "{p:?} {m:?}"
    );
    let s = j.snapshot.clone().unwrap();
    assert!(s.sims["s1"].has_part());
}

/// Cancel stops a long rotary calculation part way, within a moment
/// (#33: the spiral ran for minutes at 0% and could not be cancelled),
/// and the bar moves while it runs.
#[test]
fn cancel_stops_a_rotary_spiral_within_a_moment() {
    let mut j = opened("shaft");
    // A fine spiral over the whole shaft, the square part too.
    for (path, v) in [
        ("passes.advance", 0.1),
        ("passes.machining_tolerance", 0.002),
    ] {
        j.edit(Edit::SetParam {
            toolpath: "t4".into(),
            path: path.into(),
            value: Some(PValue::Num(Num::float(v))),
        });
        assert_eq!(j.wait_snapshot().unwrap().edit_error, None);
    }
    j.edit(Edit::SetParam {
        toolpath: "t4".into(),
        path: "geometry.x_start".into(),
        value: Some(PValue::Height(fluut_model::params::HeightSpec::new(
            "model_left",
            1.0,
        ))),
    });
    assert_eq!(j.wait_snapshot().unwrap().edit_error, None);
    j.calculate(CalcTargets::Toolpaths(vec!["t4".into()]));
    let progress = j.running.as_ref().unwrap().cx.progress.clone();
    let t0 = std::time::Instant::now();
    while progress.fraction() < 0.05 && j.running.is_some() {
        assert!(t0.elapsed().as_secs() < 120, "no progress");
        std::thread::sleep(std::time::Duration::from_millis(1));
        j.poll();
    }
    assert!(j.running.is_some(), "finished before the cancel");
    let f = progress.fraction();
    assert!(f > 0.0 && f < 1.0, "{f}");
    // The work done after the cancel, not the time it took, says how soon
    // it stopped: a slow runner does the same work, only later.
    let before = progress.fraction();
    let t = std::time::Instant::now();
    j.cancel();
    assert_eq!(j.wait(), Some(Outcome::Cancelled));
    let more = progress.fraction() - before;
    assert!(
        more < 0.5,
        "{more} of the toolpath was cut after the cancel"
    );
    // A backstop only: a calculation that ignored the cancel takes minutes.
    let took = t.elapsed();
    assert!(took.as_secs_f64() < 30.0, "cancel took {took:?}");
    let s = j.snapshot.clone().unwrap();
    assert_ne!(s.status("t4"), ToolpathStatus::Done);
    assert!(!s.paths.contains_key("t4"));
}

/// A rotary toolpath is drawn wrapped round the part (#44): the machine
/// keeps the tool over the axis (Y = 0) while A turns, so its machine
/// drawing is flat in Y; wrapped, it goes all round. An indexed Setup's
/// toolpath has one drawing, in its turned frame.
#[test]
fn rotary_toolpaths_are_drawn_wrapped_round_the_part() {
    let mut j = opened("shaft");
    j.calculate(CalcTargets::Toolpaths(vec!["t3".into()]));
    assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
    let s = j.snapshot.clone().unwrap();
    let l = &s.paths["t3"];
    assert!(l.is_rotary());
    let machine = crate::scene::Bounds::of(&l.get(crate::scene::PathFrame::Machine).points);
    assert!(machine.max[1] - machine.min[1] < 1e-3, "{machine:?}");
    let part = l.bounds.unwrap();
    assert!(part.min[1] < -10.0 && part.max[1] > 10.0, "{part:?}");
    assert!(part.min[2] < -10.0, "{part:?}");
    // Every tool tip stays outside the stock's axis: none falls inside the
    // shaft's core.
    let r = |p: &[f32; 3]| (p[1] * p[1] + p[2] * p[2]).sqrt();
    assert!(l.lines.points.iter().all(|p| r(p) > 1.0));
    // The indexed Setup based on it draws in its own frame.
    j.add_setup(SetupKind::Indexed, Some("s1"));
    assert!(matches!(j.wait(), Some(Outcome::SetupAdded { .. })));
    let id = match j.created.take() {
        Some(crate::jobs::Created::Setup(id)) => id,
        other => panic!("{other:?}"),
    };
    j.add_toolpath(&id, ToolpathTypeId::Parallel);
    assert!(matches!(j.wait(), Some(Outcome::ToolpathAdded { .. })));
    let tp = match j.created.take() {
        Some(crate::jobs::Created::Toolpath(id)) => id,
        other => panic!("{other:?}"),
    };
    j.calculate(CalcTargets::Toolpaths(vec![tp.clone()]));
    assert!(matches!(j.wait(), Some(Outcome::Calculated { .. })));
    let s = j.snapshot.clone().unwrap();
    assert!(!s.paths[&tp].is_rotary());
}

/// Tests open the sample projects where they are, in the source tree, so
/// the default worker must never journal beside them (issue #65).
#[test]
fn the_default_worker_leaves_no_journal_beside_a_sample() {
    let mut j = opened("block");
    j.edit(Edit::Model(fluut_model::edit::Edit::SetName(
        "Changed".into(),
    )));
    j.wait_snapshot();
    drop(j);
    let journal = fluut_model::journal::journal_path(&project("block"));
    assert!(!journal.exists(), "{} was written", journal.display());
}

/// A Setup based on another takes its material from it, so the tool's
/// preset for that material fills the fields the toolpath leaves empty
/// (#113). "Bottom" of the flipside project sets no material itself.
#[test]
fn an_inherited_material_gives_the_toolpath_its_preset() {
    let j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.setup("s2").unwrap().material, None);
    for t in ["t3", "t4"] {
        assert!(
            s.diagnostics(t).iter().all(|d| d.code != "param.required"),
            "{t}: {:?}",
            s.diagnostics(t)
        );
    }
}

#[test]
fn travel_goes_several_steps_at_once_and_waits_for_a_job() {
    let (mut j, _d) = fresh("travel");
    let start = j.snapshot.as_ref().unwrap().project.clone();
    let steps = j.snapshot.as_ref().unwrap().undo_labels.len();
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    j.add_toolpath("s1", ToolpathTypeId::Pocket3d);
    j.wait();
    let end = j.snapshot.as_ref().unwrap().project.clone();
    assert_eq!(j.snapshot.as_ref().unwrap().undo_labels.len(), steps + 2);
    // Further than the history reaches: nothing.
    j.travel(-(steps as isize) - 3);
    assert!(!j.is_busy());
    j.travel(-2);
    // A job runs: the next is ignored.
    j.travel(1);
    assert!(matches!(j.wait(), Some(Outcome::Undone { .. })));
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project, start);
    assert_eq!(s.redo_labels.len(), 2);
    j.travel(2);
    assert!(matches!(j.wait(), Some(Outcome::Redone { .. })));
    assert_eq!(j.snapshot.as_ref().unwrap().project, end);
}

/// An edit works out again only the machining time it can change (#123).
#[test]
fn an_edit_works_out_only_the_times_it_changes() {
    let mut j = opened("block");
    j.calculate(CalcTargets::All);
    j.wait();
    let before = j.snapshot.clone().unwrap();
    assert_eq!(before.times.len(), 3);
    assert_eq!(before.times_worked, 3);
    j.edit(Edit::SetParam {
        toolpath: "t1".into(),
        path: "tool_params.feed.cut".into(),
        value: Some(PValue::Num(Num::int(123))),
    });
    let mut after = before.clone();
    while after.revision == before.revision {
        assert!(j.wait_event());
        after = j.snapshot.clone().unwrap();
    }
    assert_eq!(after.times_worked, 4);
    assert!(after.times["t1"] > before.times["t1"]);
    assert_eq!(after.times["t2"], before.times["t2"]);
    assert_eq!(after.times["t3"], before.times["t3"]);
}

/// Snapshots keep the posts they loaded (#123).
#[test]
fn an_edit_loads_no_post_again() {
    let mut j = opened("block");
    let before = j.snapshot.clone().unwrap();
    j.edit(Edit::ReloadDefinitions);
    let mut after = before.clone();
    while after.revision == before.revision {
        assert!(j.wait_event());
        after = j.snapshot.clone().unwrap();
    }
    assert_eq!(after.posts, before.posts);
    assert_eq!(after.posts_loaded, before.posts_loaded);
}

/// Post as the window asks for it: no post named, nothing to write yet.
fn post_in_use(j: &mut Jobs) {
    j.post(crate::jobs::PostRequest {
        post: None,
        output: None,
        date: "d".into(),
        time: "t".into(),
    });
}

fn choose(j: &mut Jobs, post: &str) {
    let e = fluut_model::edit::Edit::SetPost(Some(post.into()));
    j.edit(crate::jobs::Edit::Model(e));
}

fn made(j: &mut Jobs) -> crate::jobs::Program {
    assert!(matches!(j.wait(), Some(Outcome::Programmed(_))));
    j.program.take().unwrap()
}

fn is_linuxcnc(p: &crate::jobs::Program) {
    assert_eq!((p.post.as_str(), p.named), ("fluut/linuxcnc@1", false));
    assert_eq!(p.extension, "ngc");
    assert!(
        p.files[0].contains("(Post: fluut/linuxcnc"),
        "{}",
        p.files[0]
    );
}

#[test]
fn a_post_job_uses_the_post_chosen_just_before_it() {
    let mut j = opened("block");
    choose(&mut j, "fluut/linuxcnc@1");
    post_in_use(&mut j);
    is_linuxcnc(&made(&mut j));
}

#[test]
fn a_post_chosen_while_a_job_runs_is_the_one_posted() {
    let mut j = opened("block");
    j.calculate(CalcTargets::All);
    choose(&mut j, "fluut/linuxcnc@1");
    j.wait().unwrap();
    post_in_use(&mut j);
    is_linuxcnc(&made(&mut j));
}

#[test]
fn a_program_is_not_written_when_its_project_has_changed() {
    let mut j = opened("block");
    post_in_use(&mut j);
    let p = made(&mut j);
    let out = temp("stale-write").join("out.nc");
    choose(&mut j, "fluut/linuxcnc@1");
    j.write_program(p, vec![out.clone()], Vec::new());
    assert_eq!(j.wait(), Some(Outcome::Stale));
    assert!(j.stale_program);
    assert!(!out.exists());
}

#[test]
fn a_post_that_is_not_there_is_an_error_and_no_other_is_used() {
    let mut j = opened("block");
    j.post(crate::jobs::PostRequest {
        post: Some("no/such@1".into()),
        output: None,
        date: "d".into(),
        time: "t".into(),
    });
    let Some(Outcome::Failed(d)) = j.wait() else {
        panic!("posted");
    };
    assert_eq!(d[0].code, "post.load");
    assert!(d[0].message.contains("no/such@1"), "{}", d[0].message);
    assert!(j.program.is_none());
}

// Two edits from the same snapshot, made while a job waits to run: the
// window has not seen the first when it makes the second (#131).

const FACES: &str = "geometry.drive_faces";
const CURVES: &str = "geometry.drive_curves";

/// Waits until the worker has done all it was sent.
fn idle(j: &mut Jobs) -> std::sync::Arc<Snapshot> {
    let n = j.sync();
    while j.synced < n {
        assert!(j.wait_event());
    }
    j.snapshot.clone().unwrap()
}

/// A project with a new toolpath of `kind` at the end of `s1`.
fn with_toolpath(name: &str, kind: ToolpathTypeId) -> (Jobs, String) {
    let mut j = opened(name);
    j.add_toolpath("s1", kind);
    j.wait();
    let s = idle(&mut j);
    let id = s.project.setups[0].toolpaths.last().unwrap().id.clone();
    (j, id)
}

/// Starts a calculation that waits, sends what `edits` makes of the snapshot
/// the window has, then lets all of it run.
fn during_a_job(
    j: &mut Jobs,
    edits: impl FnOnce(&Snapshot) -> Vec<Edit>,
) -> std::sync::Arc<Snapshot> {
    let seen = j.snapshot.clone().unwrap();
    let hold = j.hold();
    // A job with nothing to work out: only that it waits matters.
    j.calculate(CalcTargets::Toolpaths(Vec::new()));
    for e in edits(&seen) {
        j.edit(e);
    }
    drop(hold);
    j.wait();
    idle(j)
}

fn pick(s: &Snapshot, kind: ToolpathTypeId, id: &str, path: &str, sel: &Sel) -> Edit {
    PickMode::new(kind, id, path).hit(s, sel).unwrap()
}

fn face(n: u32) -> Sel {
    Sel::Face(format!("f-588.{n}"))
}

#[test]
fn two_faces_picked_during_a_job_both_hold() {
    let k = ToolpathTypeId::Pocket2d;
    let (mut j, id) = with_toolpath("plate2d", k);
    let s = during_a_job(&mut j, |s| {
        vec![
            pick(s, k, &id, FACES, &face(14)),
            pick(s, k, &id, FACES, &face(0)),
        ]
    });
    assert_eq!(selected(&s, &id, FACES), [face(14), face(0)]);
    // Each pick is its own undo step.
    j.undo();
    j.wait();
    let s = idle(&mut j);
    assert_eq!(selected(&s, &id, FACES), [face(14)]);
}

#[test]
fn faces_removed_and_added_during_a_job_both_hold() {
    let k = ToolpathTypeId::Pocket2d;
    let (mut j, id) = with_toolpath("plate2d", k);
    for f in [14, 0] {
        let s = idle(&mut j);
        j.edit(pick(&s, k, &id, FACES, &face(f)));
    }
    idle(&mut j);
    // A click on a picked face removes it; so does Remove; the add stays.
    let s = during_a_job(&mut j, |s| {
        vec![
            pick(s, k, &id, FACES, &face(14)),
            pick(s, k, &id, FACES, &face(1)),
            remove_edit(&id, FACES, &face(0)),
        ]
    });
    assert_eq!(selected(&s, &id, FACES), [face(1)]);
}

#[test]
fn two_faces_to_avoid_picked_during_a_job_both_hold() {
    let k = ToolpathTypeId::Parallel;
    let (mut j, id) = with_toolpath("plate2d", k);
    let path = "geometry.check_faces";
    let s = during_a_job(&mut j, |s| {
        vec![
            pick(s, k, &id, path, &face(0)),
            pick(s, k, &id, path, &face(1)),
        ]
    });
    assert_eq!(selected(&s, &id, path), [face(0), face(1)]);
}

#[test]
fn edges_picked_and_a_loop_accepted_during_a_job_all_hold() {
    let k = ToolpathTypeId::Contour2d;
    let (mut j, id) = with_toolpath("plate2d", k);
    let edge = |n: u32| Sel::Edge(format!("e-588.{n}"));
    let mut loop_len = 0;
    let s = during_a_job(&mut j, |s| {
        let mut m = PickMode::new(k, &id, CURVES);
        let first = m.hit(s, &edge(16)).unwrap();
        loop_len = m.offer.len() + 1;
        let rest = m.accept_offer().unwrap();
        vec![first, rest, pick(s, k, &id, CURVES, &face(14))]
    });
    let items = selected(&s, &id, CURVES);
    assert_eq!(items.len(), loop_len + 1, "{items:?}");
    assert!(items.contains(&edge(16)) && items.contains(&face(14)));
}

#[test]
fn a_body_left_out_and_a_scale_typed_during_a_job_both_hold() {
    let mut j = opened("plate");
    let s = during_a_job(&mut j, |s| {
        let mut m = PickMode::for_setup("s1", SetupPick::Bodies);
        vec![
            m.hit(s, &Sel::Edge("e-g1.2.0".into())).unwrap(),
            change::setup_entry(s, "s1", "scale.0", "2").unwrap(),
        ]
    });
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies, Some(vec!["b-g1.1".to_owned()]));
    assert_eq!(g.scale.map(|k| k[0].v), Some(2.0));
}

#[test]
fn the_last_body_stays_when_both_are_left_out_during_a_job() {
    let mut j = opened("plate");
    let s = during_a_job(&mut j, |s| {
        ["bodies.b-g1.1", "bodies.b-g1.2"]
            .map(|k| change::setup_entry(s, "s1", k, "false").unwrap())
            .into()
    });
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies, Some(vec!["b-g1.2".to_owned()]));
    assert!(s.edit_error.is_some());
}

#[test]
fn two_stock_margins_typed_during_a_job_both_hold() {
    let mut j = opened("block");
    let s = during_a_job(&mut j, |s| {
        [("stock.margin.0", "7"), ("stock.margin.1", "9")]
            .map(|(k, v)| change::setup_entry(s, "s1", k, v).unwrap())
            .into()
    });
    let Some(StockSpec::Block {
        margin: Some(m), ..
    }) = &s.project.setup("s1").unwrap().stock
    else {
        panic!("a block with margins");
    };
    assert_eq!((m[0].v, m[1].v), (7.0, 9.0));
}

#[test]
fn a_heights_reference_and_offset_changed_during_a_job_both_hold() {
    let mut j = opened("block");
    let path = "heights.retract";
    let s = during_a_job(&mut j, |s| {
        vec![
            change::height(s, "t1", path, Some("model_top"), None).unwrap(),
            change::height(s, "t1", path, None, Some("7")).unwrap(),
        ]
    });
    let t = s.project.toolpath("t1").unwrap().1;
    let Some(PValue::Height(h)) = t.params.get(path) else {
        panic!("a height");
    };
    assert_eq!((h.reference.as_str(), h.offset()), ("model_top", 7.0));
}

fn fixtures(s: &Snapshot) -> Vec<&'static str> {
    let f = s.project.setup("s1").unwrap().fixtures.clone();
    f.unwrap_or_default().iter().map(|f| f.kind()).collect()
}

#[test]
fn fixtures_added_and_removed_during_a_job_both_hold() {
    let mut j = opened("shaft");
    let add = |s: &Snapshot, kind| change::setup_entry(s, "s1", "fixtures.add", kind).unwrap();
    let s = during_a_job(&mut j, |s| vec![add(s, "chuck"), add(s, "tailstock")]);
    assert_eq!(fixtures(&s), ["chuck", "tailstock"]);

    // Removing the first and then editing the second: the second is still
    // the tailstock the user saw.
    let s = during_a_job(&mut j, |s| {
        [("fixtures.0.remove", "true"), ("fixtures.1.length", "31")]
            .map(|(k, v)| change::setup_entry(s, "s1", k, v).unwrap())
            .into()
    });
    assert_eq!(fixtures(&s), ["tailstock"]);
    let Some(Fixture::Tailstock { length, .. }) = s
        .project
        .setup("s1")
        .unwrap()
        .fixtures
        .as_ref()
        .map(|f| &f[0])
    else {
        panic!("a tailstock");
    };
    assert_eq!(length.v, 31.0);
}

#[test]
fn a_vise_added_to_a_three_axis_setup_during_a_job_holds_with_its_edits() {
    let mut j = opened("block");
    let s = during_a_job(&mut j, |s| {
        vec![change::setup_entry(s, "s1", "fixtures.add", "vise").unwrap()]
    });
    assert_eq!(fixtures(&s), ["vise"]);
    let s = during_a_job(&mut j, |s| {
        [("fixtures.0.depth", "3"), ("fixtures.0.opens", "X")]
            .map(|(k, v)| change::setup_entry(s, "s1", k, v).unwrap())
            .into()
    });
    let f = s.project.setup("s1").unwrap().fixtures.clone().unwrap();
    let Fixture::Vise { depth, opens, .. } = &f[0] else {
        panic!("a vise");
    };
    assert_eq!((depth.v, opens.as_str()), (3.0, "X"));
}

#[test]
fn a_fixture_removed_twice_during_a_job_removes_no_other() {
    let mut j = opened("shaft");
    for kind in ["chuck", "tailstock"] {
        let s = idle(&mut j);
        j.edit(change::setup_entry(&s, "s1", "fixtures.add", kind).unwrap());
    }
    idle(&mut j);
    let s = during_a_job(&mut j, |s| {
        let e = change::setup_entry(s, "s1", "fixtures.0.remove", "true").unwrap();
        vec![e.clone(), e]
    });
    assert_eq!(fixtures(&s), ["tailstock"]);
    assert!(s.edit_error.is_some());
}

fn order(s: &Snapshot) -> Vec<&str> {
    let t = &s.project.setups[0].toolpaths;
    t.iter().map(|t| t.id.as_str()).collect()
}

#[test]
fn a_second_move_that_no_longer_fits_is_refused() {
    let mut j = opened("block");
    let t3 = Selection::Toolpath("t3".into());
    let s = during_a_job(&mut j, |s| {
        let up = change::step(s, &t3, true).unwrap();
        vec![up.clone(), up]
    });
    assert_eq!(order(&s), ["t1", "t3", "t2"]);
    assert!(s.edit_error.is_some());
    let status = crate::vm::status::StatusVm::new(&j);
    assert!(status.failed, "{}", status.text);
}

#[test]
fn moves_of_two_toolpaths_during_a_job_both_hold() {
    let mut j = opened("block");
    let t = |id: &str| Selection::Toolpath(id.into());
    let s = during_a_job(&mut j, |s| {
        vec![
            change::step(s, &t("t1"), false).unwrap(),
            change::drop(s, &t("t3"), &t("t1")).unwrap(),
        ]
    });
    assert_eq!(order(&s), ["t2", "t3", "t1"]);
}

#[test]
fn a_step_of_the_history_is_gone_to_by_name() {
    let (mut j, _d) = fresh("travel-by-name");
    for name in ["One", "Two"] {
        j.edit(Edit::Model(fluut_model::edit::Edit::SetName(name.into())));
    }
    idle(&mut j);
    // An edit the window has not seen: the step chosen is still "One".
    j.edit(Edit::Model(fluut_model::edit::Edit::SetName(
        "Three".into(),
    )));
    j.travel(-1);
    j.wait();
    assert_eq!(idle(&mut j).project.name, "One");

    // Redo was cut off by a new edit: the step is gone, so it is refused.
    assert!(j.snapshot.as_ref().unwrap().can_redo);
    j.edit(Edit::Model(fluut_model::edit::Edit::SetName("Four".into())));
    j.travel(1);
    let Some(Outcome::Failed(d)) = j.wait() else {
        panic!("went to a step that is gone");
    };
    assert_eq!(d[0].code, "app.history.gone");
    assert_eq!(idle(&mut j).project.name, "Four");
}

/// Two tools with one number show at once on both toolpaths, without a
/// calculation, and go again when one of them changes (#167).
#[test]
fn a_tool_number_used_twice_shows_before_posting() {
    let found = |s: &Snapshot| {
        ["t1", "t2"].map(|t| {
            let d = s.diagnostics(t).iter();
            d.filter(|d| d.code == "cam.tool.number_shared").count()
        })
    };
    let tool = |j: &mut Jobs, id: &str| {
        j.edit(Edit::Model(fluut_model::edit::Edit::SetToolpathField {
            toolpath: "t1".into(),
            key: "tool".into(),
            value: Some(format!("{id:?}")),
        }));
        j.wait_snapshot().unwrap()
    };
    let mut j = opened("holes");
    assert_eq!(found(j.snapshot.as_ref().unwrap()), [0, 0]);
    // The number 2, as `shop#drill-5` has.
    let s = tool(&mut j, "fluut/starter#flat-12");
    assert_eq!(found(&s), [1, 1], "{:?}", s.edit_error);
    // Its messages after a calculation do not stay when the tool changes.
    j.calculate(CalcTargets::All);
    j.wait();
    assert_eq!(found(j.snapshot.as_ref().unwrap()), [1, 1]);
    assert_eq!(found(&tool(&mut j, "shop#flat-12")), [0, 0]);
}

pub(crate) mod plans;
