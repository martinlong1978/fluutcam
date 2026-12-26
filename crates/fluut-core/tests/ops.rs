// SPDX-License-Identifier: MIT OR Apache-2.0

//! Project operations: new project, save as, import, add Setup, add toolpath.

use fluut_core::ops::{DEFAULT_STOCK_MARGIN, default_tool};
use fluut_core::{JobState, PostOptions, Session, SetupFrame, Targets};
use fluut_model::project::{DisplayUnit, SetupKind, StockSpec, ZeroSpec, write};
use fluut_model::setup::resolve_setup;
use fluut_model::validate::{ValidateCx, validate};
use fluut_model::{Severity, ToolpathTypeId};
use std::path::{Path, PathBuf};

fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("ops-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn sample(project: &str, file: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../fluut-cli/tests/projects")
        .join(project)
        .join(file)
}

fn new(name: &str) -> (Session, PathBuf) {
    let d = dir(name);
    let s = Session::new_project(
        &d.join("np.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    (s, d)
}

fn boss(name: &str) -> (Session, PathBuf) {
    let (mut s, d) = new(name);
    s.import_model(&sample("boss", "boss.step")).unwrap();
    (s, d)
}

#[test]
fn new_project_is_a_valid_file() {
    let d = dir("new");
    let s = Session::new_project(
        &d.join("Widget"),
        DisplayUnit::Inch,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    assert_eq!(s.path.as_deref(), Some(d.join("Widget.fluut").as_path()));
    assert!(!s.is_dirty());
    let o = Session::open(&d.join("Widget.fluut"), &[]).unwrap();
    assert_eq!(o.project.name, "Widget");
    assert_eq!(o.project.units, DisplayUnit::Inch);
    assert!(o.project.setups.is_empty() && o.project.geometry.is_empty());
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    // A missing folder is a diagnostic.
    let e = Session::new_project(
        &d.join("no/such/x.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap_err();
    assert_eq!(e[0].code, "model.project.save");
}

#[test]
fn import_copies_a_file_from_outside_and_references_one_inside() {
    let (mut s, d) = new("import");
    let r = s.import_model(&sample("boss", "boss.step")).unwrap();
    assert!(r.copied && r.bodies == ["b-334"], "{r:?}");
    assert!(d.join("boss.step").is_file());
    assert_eq!(s.project.geometry[0].path, "boss.step");
    assert!(s.project.geometry[0].hash.is_some());
    assert!(s.is_dirty());
    assert_eq!(s.store.bodies().count(), 1);
    // The same file again is a clash of body ids, and nothing changes.
    let before = s.project.clone();
    let e = s.import_model(&sample("boss", "boss.step")).unwrap_err();
    assert_eq!(e[0].code, "model.import.body_ids");
    assert_eq!(s.project, before);
    // A file inside the folder is referenced where it is.
    let (mut s, d) = new("import-inside");
    std::fs::create_dir_all(d.join("parts")).unwrap();
    std::fs::copy(sample("block", "block.step"), d.join("parts/block.step")).unwrap();
    let r = s.import_model(&d.join("parts/block.step")).unwrap();
    assert!(!r.copied);
    assert_eq!(s.project.geometry[0].path, "parts/block.step");
}

#[test]
fn bad_files_are_diagnostics_and_change_nothing() {
    let (mut s, d) = new("bad");
    let before = s.project.clone();
    let bad = d.join("bad.step");
    std::fs::write(&bad, "this is not a STEP file").unwrap();
    std::fs::write(d.join("a.txt"), "x").unwrap();
    std::fs::write(d.join("cube.stl"), "solid x\nendsolid x\n").unwrap();
    for (f, code) in [
        (bad.clone(), "model.geometry.step"),
        (d.join("missing.step"), "model.import.read"),
        (d.join("a.txt"), "model.import.kind"),
    ] {
        let e = s.import_model(&f).unwrap_err();
        assert!(e.iter().any(|x| x.code == code), "{f:?}: {e:?}");
    }
    assert!(s.import_model(&d.join("cube.stl")).is_err());
    assert_eq!(s.project, before);
    assert!(s.store.bodies().next().is_none());
    // No project file yet.
    let mut loose = Session::open(&sample("boss", "boss.fluut"), &[]).unwrap();
    loose.path = None;
    assert_eq!(
        loose.import_model(&bad).unwrap_err()[0].code,
        "model.import.no_project"
    );
}

#[test]
fn a_new_three_axis_setup_has_the_documented_defaults() {
    let (mut s, _d) = boss("setup");
    let id = s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    assert_eq!(id, "s1");
    let st = s.project.setup("s1").unwrap();
    assert_eq!(st.name, "Setup 1");
    assert_eq!(st.zero, Some(ZeroSpec::default()));
    let r = resolve_setup(&s.project, "s1").unwrap();
    assert_eq!(r.machine, s.project.machine);
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    // The machine and its post resolve.
    assert!(
        s.machines().values().all(Result::is_ok),
        "{:?}",
        s.machines()
    );
    let f = SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
    let m = DEFAULT_STOCK_MARGIN.map(|v| v as f64);
    let (mn, mx, sn, sx) = (f.model.min, f.model.max, f.stock.min, f.stock.max);
    // Work zero at the stock's top front-left corner.
    assert!(sn.x().abs() < 1e-9 && sn.y().abs() < 1e-9 && sx.z().abs() < 1e-9);
    // The stock is the model bounds plus the margin (X and Y both sides, top).
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    assert!(near(mn.x() - sn.x(), m[0]) && near(sx.x() - mx.x(), m[0]));
    assert!(near(mn.y() - sn.y(), m[1]) && near(sx.y() - mx.y(), m[1]));
    assert!(near(sx.z() - mx.z(), m[2]) && near(sn.z(), mn.z()));
}

#[test]
fn based_on_inherits_and_checks_the_kind() {
    let (mut s, _d) = boss("based");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    let id = s
        .add_setup(SetupKind::ThreeAxis, Some("s1"), "Setup 2")
        .unwrap();
    let c = s.project.setup(&id).unwrap();
    assert_eq!(c.based_on.as_deref(), Some("s1"));
    assert_eq!(c.stock, Some(StockSpec::FromPrevious));
    assert!(c.kind.is_none() && c.zero.is_none());
    assert!(c.toolpaths.is_empty());
    let r = resolve_setup(&s.project, &id).unwrap();
    assert_eq!(r.machine, "fluut/generic-3axis-router@1");
    assert!(r.diagnostics.is_empty(), "{:?}", r.diagnostics);
    let e = s
        .add_setup(SetupKind::Indexed, Some("s1"), "Setup 3")
        .unwrap_err();
    assert_eq!(e.code, "setup.add.kind");
    let e = s
        .add_setup(SetupKind::ThreeAxis, Some("nope"), "x")
        .unwrap_err();
    assert_eq!(e.code, "setup.missing");
}

/// #95: every Setup uses the project's machine, so a rotary or indexed
/// Setup needs a project machine with a rotary axis; nothing is picked for
/// it.
#[test]
fn a_rotary_setup_is_refused_on_a_machine_without_a_rotary_axis() {
    let (mut s, _d) = new("rotary-3x");
    s.import_model(&sample("shaft", "shaft.step")).unwrap();
    let before = s.project.clone();
    for kind in [SetupKind::Rotary, SetupKind::Indexed] {
        let e = s.add_setup(kind, None, "Setup 1").unwrap_err();
        assert_eq!(e.code, "setup.add.machine");
        assert!(
            e.message
                .contains("`fluut/generic-3axis-router@1` has none")
                && e.message.contains("change the project machine first"),
            "{}",
            e.message
        );
    }
    assert_eq!(s.project, before);
}

#[test]
fn rotary_and_indexed_setups_get_a_cylinder_stock() {
    let d = dir("rotary");
    let mut s = Session::new_project(
        &d.join("np.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_ROTARY,
    )
    .unwrap();
    let e = s.add_setup(SetupKind::Rotary, None, "Setup 1").unwrap_err();
    assert_eq!(e.code, "setup.add.no_model");
    s.import_model(&sample("shaft", "shaft.step")).unwrap();
    s.add_setup(SetupKind::Rotary, None, "Setup 1").unwrap();
    s.add_setup(SetupKind::Indexed, Some("s1"), "Setup 2")
        .unwrap();
    for id in ["s1", "s2"] {
        let r = resolve_setup(&s.project, id).unwrap();
        assert!(r.diagnostics.is_empty(), "{id}: {:?}", r.diagnostics);
        SetupFrame::new(&r, s.store.bodies().cloned().collect()).unwrap();
    }
    assert!(
        s.machines().values().all(Result::is_ok),
        "{:?}",
        s.machines()
    );
    let r = resolve_setup(&s.project, "s1").unwrap();
    assert_eq!(r.machine, fluut_core::ops::MACHINE_ROTARY);
}

/// #95: the refusal is in the session, so every way to a rotary Setup
/// meets it: a kind change (inspector), a Setup added as text (scripts),
/// a group of edits. A machine without a rotary axis is refused while
/// rotary Setups exist, naming them.
#[test]
fn edits_never_leave_a_rotary_setup_on_a_machine_without_a_rotary_axis() {
    use fluut_model::edit::Edit;
    let (mut s, _d) = boss("rotary-edits");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    let before = s.project.clone();
    let kind = Edit::set_setup_field("s1", "kind", Some("\"rotary\""));
    for e in [
        kind.clone(),
        Edit::set_setup_field("s1", "kind", Some("\"indexed\"")),
        Edit::AddSetup {
            at: None,
            text: "[[setup]]\nid = \"s9\"\nname = \"Turn\"\nkind = \"rotary\"\n".into(),
        },
        Edit::Group {
            label: "Two".into(),
            edits: vec![Edit::SetName("x".into()), kind.clone()],
        },
    ] {
        let m = s.apply(e.clone()).unwrap_err().0;
        assert!(
            m.contains("`fluut/generic-3axis-router@1` has no rotary axis")
                && m.contains("change the project machine first"),
            "{e:?}: {m}"
        );
        assert_eq!(s.project, before, "{e:?}");
    }
    // On a rotary machine the kind changes; back on the 3-axis router it
    // is refused, naming the Setup.
    s.apply(Edit::SetMachine(fluut_core::ops::MACHINE_ROTARY.into()))
        .unwrap();
    s.apply(kind).unwrap();
    let with_rotary = s.project.clone();
    let m = s
        .apply(Edit::SetMachine(fluut_core::ops::MACHINE_THREE_AXIS.into()))
        .unwrap_err()
        .0;
    assert!(
        m.contains("the machine `fluut/generic-3axis-router@1` has no rotary axis")
            && m.contains("`Setup 1`")
            && m.contains("change their kind or delete them first"),
        "{m}"
    );
    assert_eq!(s.project, with_rotary);
    // Other edits of the project are not checked.
    s.apply(Edit::SetName("y".into())).unwrap();
}

/// #95: a new project is on a machine from the start.
#[test]
fn a_new_project_names_its_machine() {
    let d = dir("new-machine");
    let s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_ROTARY,
    )
    .unwrap();
    let text = std::fs::read_to_string(d.join("p.fluut")).unwrap();
    assert!(
        text.contains("\nmachine = \"fluut/generic-4axis-router@1\"\n"),
        "{text}"
    );
    assert_eq!(s.project.machine, fluut_core::ops::MACHINE_ROTARY);
    // The default is the generic 3-axis router.
    assert_eq!(
        fluut_core::ops::MACHINE_THREE_AXIS,
        "fluut/generic-3axis-router@1"
    );
    // A machine the library does not have: nothing is made.
    let e = Session::new_project(&d.join("q.fluut"), DisplayUnit::Mm, "user/none@1").unwrap_err();
    assert_eq!(e[0].code, "project.machine.unknown");
    assert!(!d.join("q.fluut").exists());
    // The choices: the built-in machines, and those beside the file.
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/mill.machine.toml"),
        "format = 'fluut.machine/1'\nid = 'shop/mill'\nversion = '1.0'\nname = 'Mill'\n",
    )
    .unwrap();
    let refs: Vec<String> = Session::new_project_machines(&d.join("r.fluut"))
        .into_iter()
        .map(|m| m.reference)
        .collect();
    assert_eq!(
        refs,
        [
            "fluut/generic-3axis-router@1",
            "fluut/generic-4axis-router@1",
            "shop/mill@1"
        ]
    );
    let s = Session::new_project(&d.join("r.fluut"), DisplayUnit::Mm, "shop/mill@1").unwrap();
    assert_eq!(s.project.machine, "shop/mill@1");
}

/// #95: an edit cannot leave the project with a machine it cannot load.
#[test]
fn the_project_machine_changes_by_an_edit_and_never_to_an_unknown_one() {
    use fluut_model::edit::Edit;
    let (mut s, _d) = boss("set-machine");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    s.apply(Edit::SetMachine(fluut_core::ops::MACHINE_ROTARY.into()))
        .unwrap();
    let r = resolve_setup(&s.project, "s1").unwrap();
    assert_eq!(r.machine, fluut_core::ops::MACHINE_ROTARY);
    assert_eq!(s.undo_label().as_deref(), Some("Change project machine"));
    let before = s.project.clone();
    for e in [
        Edit::SetMachine("user/none@1".into()),
        Edit::SetMachine(String::new()),
        // A Setup has no machine of its own.
        Edit::set_setup_field("s1", "machine", Some("\"user/none@1\"")),
    ] {
        assert!(s.apply(e.clone()).is_err(), "{e:?}");
        assert_eq!(s.project, before, "{e:?}");
    }
}

/// #69: the post of the project's programs is the machine's until one is
/// chosen; a change of machine goes back to the machine's, in one undo step.
#[test]
fn the_post_is_the_machines_until_one_is_chosen() {
    use fluut_core::PostInUse;
    use fluut_model::edit::Edit;
    let (mut s, d) = boss("post-in-use");
    let used = |s: &Session| {
        let p: PostInUse = s.post_in_use().unwrap();
        (p.reference, p.from_machine)
    };
    let machine = |r: &str| (r.to_owned(), true);
    assert_eq!(used(&s), machine("fluut/gcode@1"));
    s.apply(Edit::SetPost(Some("fluut/grbl@1".into()))).unwrap();
    assert_eq!(used(&s), ("fluut/grbl@1".to_owned(), false));
    assert_eq!(s.undo_label().as_deref(), Some("Choose post"));
    s.apply(Edit::SetMachine(fluut_core::ops::MACHINE_ROTARY.into()))
        .unwrap();
    assert_eq!(used(&s), machine("fluut/linuxcnc-4x@1"));
    // One step back: the old machine, with the post chosen on it.
    s.undo().unwrap();
    assert_eq!(used(&s), ("fluut/grbl@1".to_owned(), false));
    s.undo().unwrap();
    assert_eq!(used(&s), machine("fluut/gcode@1"));
    // A post the library does not have, or that is no post of its own, is
    // not chosen.
    for bad in ["user/none@1", "fluut/mixin/rotary-a@1"] {
        let e = s.apply(Edit::SetPost(Some(bad.into()))).unwrap_err().0;
        assert!(e.contains(bad), "{e}");
    }
    assert_eq!(s.project.post, None);
    // A machine that names no post: one has to be chosen.
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/mill.machine.toml"),
        "format = 'fluut.machine/1'\nid = 'shop/mill'\nversion = '1.0'\n",
    )
    .unwrap();
    s.reload_definitions();
    s.apply(Edit::SetMachine("shop/mill@1".into())).unwrap();
    let e = s.post_in_use().unwrap_err();
    assert_eq!(e.code, "post.none");
    assert!(e.message.contains("shop/mill@1"), "{}", e.message);
}

/// The names of a program of several files (#69): one rule for the window,
/// the command line and scripts.
#[test]
fn a_program_of_several_files_numbers_them_from_the_second() {
    use fluut_core::post_files;
    let names = |p: &str, n| -> Vec<String> {
        post_files(std::path::Path::new(p), n)
            .iter()
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .collect()
    };
    assert_eq!(names("d/out.ngc", 1), ["d/out.ngc"]);
    assert_eq!(
        names("d/out.ngc", 3),
        ["d/out.ngc", "d/out.2.ngc", "d/out.3.ngc"]
    );
    assert_eq!(names("out", 2), ["out", "out.2"]);
}

/// Files that go on with the names of the program are those of an earlier one
/// (#182): up to the first gap, and no folder.
#[test]
fn files_after_the_last_of_the_program_are_left_over() {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("leftover");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("part.5.nc")).unwrap();
    for f in [
        "part.nc",
        "part.2.nc",
        "part.3.nc",
        "part.4.nc",
        "part.6.nc",
        "other.2.nc",
    ] {
        std::fs::write(d.join(f), "old").unwrap();
    }
    let left = |first: &str, count| -> Vec<String> {
        fluut_core::leftover_files(&d.join(first), count)
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
            .collect()
    };
    assert_eq!(left("part.nc", 1), ["part.2.nc", "part.3.nc", "part.4.nc"]);
    assert_eq!(left("part.nc", 3), ["part.4.nc"]);
    assert!(left("part.nc", 4).is_empty());
    // `other.nc` is not there yet, its second file is.
    assert_eq!(left("other.nc", 1), ["other.2.nc"]);
    assert!(left("part.ngc", 1).is_empty());
}

/// #95: a machine file removed while the project is open stops the
/// calculation with the error that names it, not a guess.
#[test]
fn a_machine_removed_while_open_fails_its_toolpaths() {
    let (mut s, d) = boss("machine-gone");
    std::fs::create_dir_all(d.join("machines")).unwrap();
    std::fs::write(
        d.join("machines/mill.machine.toml"),
        "format = 'fluut.machine/1'\nid = 'shop/mill'\nversion = '1.0'\n",
    )
    .unwrap();
    s.reload_definitions();
    s.apply(fluut_model::edit::Edit::SetMachine("shop/mill@1".into()))
        .unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    std::fs::remove_file(d.join("machines/mill.machine.toml")).unwrap();
    s.reload_definitions();
    let r = s.calculate(&Targets::All);
    assert_eq!(r[0].state, JobState::Failed);
    assert_eq!(r[0].diagnostics[0].code, "project.machine.unknown");
    let posts = s.library.mem_store(fluut_model::library::DefKind::Post);
    let e = s
        .post("fluut/linuxcnc", &posts, &PostOptions::default())
        .unwrap_err();
    assert!(
        e.iter().any(|d| d.code == "project.machine.unknown"),
        "{e:?}"
    );
}

#[test]
fn toolpath_defaults_by_type() {
    let (mut s, _d) = boss("tp");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    for k in ToolpathTypeId::ALL {
        let t = default_tool(k);
        assert!(t.is_empty() == (k == ToolpathTypeId::ManualNc));
        assert!(t.is_empty() || s.tools.get(t).is_some(), "{k}: {t}");
    }
    let id = s
        .add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    assert_eq!(id, "t1");
    let (st, t) = s.project.toolpath("t1").unwrap();
    assert_eq!(t.tool, "fluut/starter#ball-6");
    let cx = ValidateCx {
        material: st.material.as_deref(),
        ..ValidateCx::new(s.tools.get(&t.tool))
    };
    let errors: Vec<_> = validate(t, &cx)
        .into_iter()
        .filter(|d| d.severity == Severity::Error)
        .collect();
    assert!(errors.is_empty(), "{errors:?}");
    // A 2-D type has no selection yet, which validation says.
    s.add_toolpath("s1", ToolpathTypeId::Pocket2d, "Pocket 1")
        .unwrap();
    let (st, t) = s.project.toolpath("t2").unwrap();
    let cx = ValidateCx {
        material: st.material.as_deref(),
        ..ValidateCx::new(s.tools.get(&t.tool))
    };
    assert!(
        validate(t, &cx)
            .iter()
            .any(|d| d.code == "param.geometry.drive.empty")
    );
    assert_eq!(
        s.add_toolpath("nope", ToolpathTypeId::Face, "x")
            .unwrap_err()
            .code,
        "setup.missing"
    );
}

#[test]
fn new_import_setup_toolpath_calculate_post_save() {
    let (mut s, d) = boss("e2e");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    let reports = s.calculate(&Targets::All);
    assert!(
        reports
            .iter()
            .all(|r| matches!(r.state, JobState::Done { .. })),
        "{reports:?}"
    );
    let opts = PostOptions {
        date: "2026-11-04".into(),
        time: "12:00:00".into(),
        notes: String::new(),
    };
    let (out, _) = s
        .post(
            "fluut/linuxcnc",
            &fluut_post::builtin::builtin_store(),
            &opts,
        )
        .unwrap();
    assert!(out.files[0].contains("G1"), "{}", out.files[0]);
    // Save, reopen, save again: the same bytes.
    assert!(s.is_dirty());
    s.save().unwrap();
    assert!(!s.is_dirty());
    let path = d.join("np.fluut");
    let first = std::fs::read(&path).unwrap();
    assert_eq!(first, write(&s.project).into_bytes());
    let mut o = Session::open(&path, &[]).unwrap();
    assert_eq!(o.project, s.project);
    o.save().unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), first);
}

#[test]
fn each_operation_is_one_undo_step() {
    let (mut s, _d) = new("undo");
    let mut states = vec![s.project.clone()];
    s.import_model(&sample("boss", "boss.step")).unwrap();
    states.push(s.project.clone());
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    states.push(s.project.clone());
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    states.push(s.project.clone());
    assert!(s.can_undo() && !s.can_redo());
    for i in (0..3).rev() {
        s.undo().unwrap();
        assert_eq!(s.project, states[i], "undo to {i}");
    }
    assert!(!s.can_undo() && s.can_redo());
    // The model store follows the project.
    assert_eq!(s.store.bodies().count(), 0);
    for (i, st) in states.iter().enumerate().skip(1) {
        s.redo().unwrap();
        assert_eq!(s.project, *st, "redo to {i}");
    }
    assert_eq!(s.store.bodies().count(), 1);
}

#[test]
fn dirty_follows_the_saved_state() {
    let (mut s, _d) = boss("dirty");
    assert!(s.is_dirty());
    s.save().unwrap();
    assert!(!s.is_dirty());
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    assert!(s.is_dirty());
    s.undo().unwrap();
    assert!(!s.is_dirty());
    s.redo().unwrap();
    assert!(s.is_dirty());
}

#[test]
fn save_as_copies_what_the_project_needs_and_keeps_undo() {
    let (mut s, d) = boss("saveas");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    // A project-layer tool library beside the project.
    std::fs::create_dir_all(d.join("tools")).unwrap();
    std::fs::copy(sample("boss", "tools/shop.toml"), d.join("tools/shop.toml")).unwrap();
    let other = d.join("elsewhere");
    s.save_as(&other.join("copy.fluut")).unwrap();
    assert!(!s.is_dirty());
    assert!(other.join("boss.step").is_file() && other.join("tools/shop.toml").is_file());
    let first = std::fs::read(other.join("copy.fluut")).unwrap();
    assert_eq!(first, write(&s.project).into_bytes());
    let mut o = Session::open(&other.join("copy.fluut"), &[]).unwrap();
    assert!(o.warnings.is_empty(), "{:?}", o.warnings);
    assert_eq!(o.store.bodies().count(), 1);
    o.save().unwrap();
    assert_eq!(std::fs::read(other.join("copy.fluut")).unwrap(), first);
    // The history survives, and later saves go to the new file.
    s.add_toolpath("s1", ToolpathTypeId::Face, "Face 1")
        .unwrap();
    s.undo().unwrap();
    s.undo().unwrap();
    assert!(s.project.setups.is_empty() && s.is_dirty());
    s.save().unwrap();
    assert_eq!(
        Session::open(&other.join("copy.fluut"), &[])
            .unwrap()
            .project,
        s.project
    );
}

#[test]
fn duplicate_copies_a_toolpath_after_itself_in_one_undo_step() {
    let (mut s, _d) = boss("duplicate");
    let setup = s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    let t = s
        .add_toolpath(&setup, ToolpathTypeId::Parallel, "Finish")
        .unwrap();
    let last = s
        .add_toolpath(&setup, ToolpathTypeId::Contour, "Last")
        .unwrap();
    let copy = s.duplicate_toolpath(&t, "Finish copy").unwrap();
    let order: Vec<&str> = s
        .project
        .setup(&setup)
        .unwrap()
        .toolpaths
        .iter()
        .map(|x| x.id.as_str())
        .collect();
    assert_eq!(order, [t.as_str(), copy.as_str(), last.as_str()]);
    let (_, c) = s.project.toolpath(&copy).unwrap();
    assert_eq!(c.name, "Finish copy");
    assert_eq!(c.kind(), ToolpathTypeId::Parallel);
    s.undo().unwrap();
    assert!(s.project.toolpath(&copy).is_none());
    assert!(s.duplicate_toolpath("nope", "x").is_err());
}

#[test]
fn duplicate_copies_a_setup_with_its_toolpaths_in_one_undo_step() {
    let (mut s, _d) = boss("duplicate-setup");
    let top = s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    let mid = s
        .add_setup(SetupKind::ThreeAxis, Some(&top), "Mid")
        .unwrap();
    let a = s
        .add_toolpath(&mid, ToolpathTypeId::Parallel, "Finish")
        .unwrap();
    let b = s
        .add_toolpath(&mid, ToolpathTypeId::Contour, "Edge")
        .unwrap();
    let child = s
        .add_setup(SetupKind::ThreeAxis, Some(&mid), "Child")
        .unwrap();
    let before = s.project.clone();
    let copy = s.duplicate_setup(&mid, "Mid copy").unwrap();
    let order: Vec<&str> = s.project.setups.iter().map(|x| x.id.as_str()).collect();
    assert_eq!(
        order,
        [top.as_str(), mid.as_str(), copy.as_str(), child.as_str()]
    );
    let (old, new) = (before.setup(&mid).unwrap(), s.project.setup(&copy).unwrap());
    assert_eq!(new.name, "Mid copy");
    // Every other setting, with the same parent and stock chaining.
    let mut expected = old.clone();
    expected.id = copy.clone();
    expected.name = "Mid copy".to_owned();
    for (t, n) in expected.toolpaths.iter_mut().zip(&new.toolpaths) {
        assert!(![&a, &b].contains(&&n.id), "{} is not new", n.id);
        t.id = n.id.clone();
    }
    assert_eq!(*new, expected);
    assert_ne!(new.toolpaths[0].id, new.toolpaths[1].id);
    // The original and what is based on it are untouched.
    assert_eq!(s.project.setup(&mid), before.setup(&mid));
    assert_eq!(s.project.setup(&child), before.setup(&child));
    s.undo().unwrap();
    assert_eq!(s.project, before);
    assert!(s.duplicate_setup("nope", "x").is_err());
}

/// A user template made from toolpath `t1` and a project template made from
/// Setup `s1`, both loaded in the session's library (#54).
fn with_templates(s: &mut Session) {
    use fluut_model::library::{DefKind, LayerKind};
    use fluut_model::template::{Source, save_text};
    let tp = save_text(
        &s.project,
        Source::Toolpath("t1"),
        "user/my-parallel",
        "My parallel",
    )
    .unwrap();
    s.library
        .add(DefKind::Template, LayerKind::User, "user.toml", &tp)
        .unwrap();
    let su = save_text(&s.project, Source::Setup("s1"), "user/my-setup", "My setup").unwrap();
    s.library
        .add(DefKind::Template, LayerKind::Project, "project.toml", &su)
        .unwrap();
}

#[test]
fn applying_a_toolpath_template_adds_one_toolpath_in_one_undo_step() {
    use fluut_core::ops::TemplateTarget;
    let (mut s, _d) = boss("tpl_tp");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    with_templates(&mut s);
    let id = s
        .apply_template(
            "user/my-parallel",
            TemplateTarget::Toolpath {
                setup: "s1",
                name: "Fresh",
            },
        )
        .unwrap();
    assert_eq!(id, "t2");
    let (_, t) = s.project.toolpath("t2").unwrap();
    assert_eq!(t.name, "Fresh");
    assert_eq!(t.kind(), ToolpathTypeId::Parallel);
    assert_eq!(t.tool, "fluut/starter#ball-6");
    assert_eq!(t.template.as_deref(), Some("user/my-parallel@1.0"));
    assert_eq!(s.project.setup("s1").unwrap().toolpaths.len(), 2);
    s.undo().unwrap();
    assert_eq!(s.project.setup("s1").unwrap().toolpaths.len(), 1);
    // A Setup template is not a toolpath template, and a missing Setup or
    // template is a diagnostic that changes nothing.
    for (r, target) in [
        (
            "user/my-setup",
            TemplateTarget::Toolpath {
                setup: "s1",
                name: "x",
            },
        ),
        (
            "user/my-parallel",
            TemplateTarget::Toolpath {
                setup: "nope",
                name: "x",
            },
        ),
        ("user/missing", TemplateTarget::Setup { name: "x" }),
    ] {
        assert!(s.apply_template(r, target).is_err(), "{r}");
    }
    assert_eq!(s.project.setup("s1").unwrap().toolpaths.len(), 1);
}

#[test]
fn applying_a_setup_template_adds_a_setup_with_its_toolpaths_in_one_undo_step() {
    use fluut_core::ops::TemplateTarget;
    let (mut s, _d) = boss("tpl_setup");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    s.add_toolpath("s1", ToolpathTypeId::Parallel, "Parallel 1")
        .unwrap();
    with_templates(&mut s);
    let id = s
        .apply_template("user/my-setup", TemplateTarget::Setup { name: "Second" })
        .unwrap();
    assert_eq!(id, "s2");
    let two = s.project.setup("s2").unwrap();
    assert_eq!(two.name, "Second");
    assert!(two.geometry.is_none());
    assert_eq!(two.toolpaths.len(), 1);
    assert_eq!(two.toolpaths[0].name, "Parallel 1");
    assert_ne!(two.toolpaths[0].id, "t1");
    s.undo().unwrap();
    assert!(s.project.setup("s2").is_none());
    assert_eq!(s.project.setups.len(), 1);
}

/// A toolpath made from a pick has it in its geometry, as one undo step
/// (#72).
#[test]
fn a_toolpath_made_from_a_pick_holds_it() {
    let (mut s, _d) = boss("tp-seed");
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    let face = fluut_model::Sel::Face("f-x.1".into());
    let id = s
        .add_toolpath_with(
            "s1",
            ToolpathTypeId::Pocket2d,
            "Pocket 1",
            Some(("geometry.drive_faces", vec![face.clone()])),
        )
        .unwrap();
    let held = |s: &Session| {
        let t = s.project.toolpath(&id)?.1;
        t.params.get("geometry.drive_faces").cloned()
    };
    assert_eq!(held(&s), Some(fluut_model::PValue::Selection(vec![face])));
    s.undo().unwrap();
    assert!(s.project.toolpath(&id).is_none());
}
