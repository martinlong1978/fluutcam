// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::CalcTargets;
use crate::scene::PathFrame;
use crate::session::tests::opened;
use std::collections::BTreeSet;

fn vm_with(j: &Jobs, stage: Stage, selection: &Selection) -> RibbonVm {
    RibbonVm::new(
        j,
        RibbonCx {
            stage,
            selection,
            playback: &Playback::default(),
            path_frame: crate::scene::PathFrame::Part,
        },
    )
}

fn vm(j: &Jobs, stage: Stage) -> RibbonVm {
    vm_with(j, stage, &Selection::None)
}

fn ids(r: &RibbonVm) -> Vec<&'static str> {
    r.commands().map(|c| c.command.id()).collect()
}

#[test]
fn enabling_follows_project_and_job() {
    let j = Jobs::start(|| {});
    let r = vm(&j, Stage::Model);
    assert!(r.enabled(Command::Open));
    assert!(!r.enabled(Command::Calculate) && !r.enabled(Command::Post));
    assert!(!r.enabled(Command::Cancel));

    let mut j = opened("boss");
    let r = vm(&j, Stage::Model);
    assert!(r.enabled(Command::Calculate) && r.enabled(Command::Post));
    assert!(r.enabled(Command::Simulate));
    j.calculate(CalcTargets::All);
    let r = vm(&j, Stage::Model);
    assert!(r.enabled(Command::Cancel));
    assert!(!r.enabled(Command::Open) && !r.enabled(Command::Calculate));
    assert!(!r.enabled(Command::Simulate));
    j.wait();
    assert!(vm(&j, Stage::Model).enabled(Command::Post));
}

#[test]
fn ids_are_pinned_and_unique() {
    let all = Command::all();
    let unique: BTreeSet<_> = all.iter().map(|c| c.id()).collect();
    assert_eq!(unique.len(), all.len());
    let pinned = [
        (Command::NewProject, "project.new"),
        (Command::Open, "project.open"),
        (Command::Save, "project.save"),
        (Command::SaveAs, "project.save_as"),
        (Command::ImportModel, "model.import"),
        (Command::Reimport, "model.reimport"),
        (Command::Undo, "edit.undo"),
        (Command::Redo, "edit.redo"),
        (Command::NewSetup(SetupKind::ThreeAxis), "setup.new_3axis"),
        (Command::NewSetup(SetupKind::Rotary), "setup.new_rotary"),
        (Command::NewSetup(SetupKind::Indexed), "setup.new_indexed"),
        (Command::NewSetupBasedOn, "setup.new_based_on"),
        (
            Command::NewBasedOn(SetupKind::ThreeAxis),
            "setup.new_based_on:three_axis",
        ),
        (
            Command::NewBasedOn(SetupKind::Rotary),
            "setup.new_based_on:rotary",
        ),
        (
            Command::NewBasedOn(SetupKind::Indexed),
            "setup.new_based_on:indexed",
        ),
        (Command::BaseOn, "setup.base_on"),
        (Command::Detach, "setup.detach"),
        (Command::Stock, "setup.stock"),
        (Command::WorkZero, "setup.work_zero"),
        (Command::CalculateSelected, "toolpath.calculate_selected"),
        (Command::Calculate, "toolpath.calculate_all"),
        (Command::Simulate, "simulation.run"),
        (Command::StepBack, "simulation.step_back"),
        (Command::PlayPause, "simulation.play_pause"),
        (Command::StepForward, "simulation.step_forward"),
        (Command::Post, "post.all"),
        (Command::Cancel, "job.cancel"),
        (Command::ImportTools, "library.import_tools"),
        (Command::AddToolLibrary, "library.add_tool_library"),
        (Command::ImportPost, "library.import_post"),
        (Command::LibraryTools, "library.tools"),
        (Command::LibraryMachines, "library.machines"),
        (Command::LibraryPosts, "library.posts"),
        (Command::RollClockwise, "view.roll_cw"),
        (Command::RollAnticlockwise, "view.roll_ccw"),
        (Command::MachineAxes, "view.machine_axes"),
    ];
    assert_eq!(all.len(), pinned.len() + ToolpathTypeId::ALL.len());
    for (c, id) in pinned {
        assert_eq!(c.id(), id);
    }
    for t in ToolpathTypeId::ALL {
        assert_eq!(
            Command::AddToolpath(t).id(),
            format!("toolpath.add:{}", t.as_str())
        );
    }
}

#[test]
fn every_command_has_a_message() {
    for c in Command::all() {
        let l = c.label();
        assert!(!l.is_empty() && !l.contains("ribbon-"), "{l}");
        assert!(!l.contains("toolpath-type-"), "{l}");
    }
    for s in Stage::ALL {
        assert!(!s.label().contains("ribbon-"));
    }
}

#[test]
fn stages_hold_their_commands() {
    let j = Jobs::start(|| {});
    assert_eq!(
        ids(&vm(&j, Stage::Model)),
        [
            "project.new",
            "project.open",
            "project.save",
            "project.save_as",
            "model.import",
            "model.reimport",
            "view.roll_cw",
            "view.roll_ccw",
            "edit.undo",
            "edit.redo",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Setup)),
        [
            "setup.new_3axis",
            "setup.new_rotary",
            "setup.new_indexed",
            "setup.new_based_on",
            "setup.base_on",
            "setup.detach",
            "setup.stock",
            "setup.work_zero",
            "view.roll_cw",
            "view.roll_ccw",
            "edit.undo",
            "edit.redo",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Simulate)),
        [
            "simulation.run",
            "simulation.play_pause",
            "simulation.step_back",
            "simulation.step_forward",
            "view.machine_axes",
            "view.roll_cw",
            "view.roll_ccw",
            "edit.undo",
            "edit.redo",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Post)),
        [
            "post.all",
            "view.roll_cw",
            "view.roll_ccw",
            "edit.undo",
            "edit.redo",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Library)),
        [
            "library.import_tools",
            "library.add_tool_library",
            "library.import_post",
            "library.tools",
            "library.machines",
            "library.posts",
            "view.roll_cw",
            "view.roll_ccw",
            "edit.undo",
            "edit.redo",
            "job.cancel"
        ]
    );
    let t = vm(&j, Stage::Toolpaths);
    let groups: Vec<_> = t.groups.iter().map(|g| g.id).collect();
    assert_eq!(
        groups,
        [
            GroupId::Gallery(Category::TwoD),
            GroupId::Gallery(Category::Holes),
            GroupId::Gallery(Category::ThreeD),
            GroupId::Gallery(Category::Rotary),
            GroupId::Gallery(Category::Utility),
            GroupId::Calculate,
            GroupId::Show,
            GroupId::View,
            GroupId::Edit,
            GroupId::Job
        ]
    );
}

#[test]
fn every_command_is_on_a_stage() {
    let j = Jobs::start(|| {});
    // A command in a menu of the ribbon is on its stage too.
    let shown: BTreeSet<_> = Stage::ALL
        .into_iter()
        .flat_map(|s| {
            vm(&j, s)
                .all_commands()
                .into_iter()
                .map(Command::id)
                .collect::<Vec<_>>()
        })
        .collect();
    for c in Command::all() {
        assert!(shown.contains(c.id()), "{}", c.id());
    }
}

#[test]
fn only_the_library_is_still_to_come() {
    let j = opened("block");
    let coming = crate::text::tr("ribbon-coming");
    let mut library = 0;
    for s in Stage::ALL {
        for c in vm_with(&j, s, &Selection::Setup("s1".into())).commands() {
            assert_eq!(c.tooltip.contains(&coming), !c.command.wired());
            if !c.command.wired() {
                assert!(!c.enabled, "{}", c.command.id());
                assert_eq!(s, Stage::Library);
                library += 1;
            } else if matches!(c.command, Command::Undo | Command::Redo) {
                // Nothing to undo in a freshly opened project.
                assert!(!c.enabled);
            }
        }
    }
    // Tools and Posts; Machines is built.
    assert_eq!(library, 2);
    let r = vm_with(&j, Stage::Library, &Selection::Setup("s1".into()));
    assert!(r.enabled(Command::LibraryMachines));
}

#[test]
fn project_commands_follow_the_project_and_the_job() {
    let none = Jobs::start(|| {});
    let r = vm(&none, Stage::Model);
    assert!(r.enabled(Command::NewProject) && r.enabled(Command::Open));
    for c in [Command::Save, Command::SaveAs, Command::ImportModel] {
        assert!(!r.enabled(c), "{}", c.id());
    }
    let mut j = opened("block");
    let r = vm(&j, Stage::Model);
    for c in [
        Command::NewProject,
        Command::Save,
        Command::SaveAs,
        Command::ImportModel,
        Command::Reimport,
        Command::NewSetup(SetupKind::Rotary),
        Command::NewSetupBasedOn,
        Command::Stock,
        Command::WorkZero,
        Command::AddToolpath(ToolpathTypeId::Parallel),
    ] {
        assert!(r.enabled(c), "{}", c.id());
    }
    // A running job disables everything but Cancel.
    j.calculate(CalcTargets::All);
    let r = vm(&j, Stage::Model);
    for c in [
        Command::NewProject,
        Command::Save,
        Command::ImportModel,
        Command::Undo,
        Command::NewSetup(SetupKind::ThreeAxis),
        Command::AddToolpath(ToolpathTypeId::Parallel),
    ] {
        assert!(!r.enabled(c), "{}", c.id());
    }
    j.wait();
}

#[test]
fn undo_and_redo_follow_the_history() {
    let mut j = opened("block");
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    let r = vm(&j, Stage::Model);
    assert!(r.enabled(Command::Undo) && !r.enabled(Command::Redo));
    j.undo();
    j.wait();
    let r = vm(&j, Stage::Model);
    assert!(!r.enabled(Command::Undo) && r.enabled(Command::Redo));
}

#[test]
fn reimport_needs_geometry_and_a_setup_needs_a_selection_to_be_based_on() {
    let mut j = Jobs::start(|| {});
    j.new_project(
        std::env::temp_dir().join(format!("fluut-vm-ribbon-{}", std::process::id())),
        fluut_model::project::DisplayUnit::Mm,
    );
    j.wait();
    let r = vm(&j, Stage::Model);
    assert!(!r.enabled(Command::Reimport) && !r.enabled(Command::NewSetupBasedOn));
    assert!(r.enabled(Command::NewSetup(SetupKind::ThreeAxis)));
    assert!(!r.enabled(Command::Stock));
}

#[test]
fn shortcuts_are_pinned_and_say_cmd_on_macos() {
    let key = |c: Command| c.shortcut().map(|s| s.text_for(false));
    assert_eq!(key(Command::NewProject).as_deref(), Some("Ctrl+N"));
    assert_eq!(key(Command::SaveAs).as_deref(), Some("Ctrl+Shift+S"));
    assert_eq!(key(Command::ImportModel).as_deref(), Some("Ctrl+I"));
    assert_eq!(key(Command::Undo).as_deref(), Some("Ctrl+Z"));
    assert_eq!(key(Command::Redo).as_deref(), Some("Ctrl+Y"));
    assert_eq!(
        Command::Redo.alt_shortcut().map(|s| s.text_for(false)),
        Some("Ctrl+Shift+Z".to_owned())
    );
    assert_eq!(
        Command::SaveAs.shortcut().unwrap().text_for(true),
        "Cmd+Shift+S"
    );
    let unique: BTreeSet<_> = Command::all()
        .into_iter()
        .flat_map(|c| [c.shortcut(), c.alt_shortcut()])
        .flatten()
        .map(|s| s.text_for(false))
        .collect();
    assert_eq!(unique.len(), 8);

    let j = Jobs::start(|| {});
    let r = vm(&j, Stage::Model);
    let save = r.commands().find(|c| c.command == Command::Save).unwrap();
    let keys = if cfg!(target_os = "macos") {
        "Cmd+S"
    } else {
        "Ctrl+S"
    };
    assert!(
        save.tooltip.starts_with(&format!("Save ({keys})")),
        "{}",
        save.tooltip
    );
}

#[test]
fn gallery_without_a_project_shows_every_type_once() {
    let j = Jobs::start(|| {});
    let t = vm(&j, Stage::Toolpaths).gallery_types();
    assert_eq!(t.len(), ToolpathTypeId::ALL.len());
    let unique: BTreeSet<_> = t.iter().map(|t| t.as_str()).collect();
    assert_eq!(unique.len(), t.len());
}

#[test]
fn galleries_show_the_types_of_the_setup_kind() {
    let names = |t: Vec<ToolpathTypeId>| -> BTreeSet<&'static str> {
        t.into_iter().map(ToolpathTypeId::as_str).collect()
    };
    let not_rotary = names(
        ToolpathTypeId::ALL
            .into_iter()
            .filter(|t| !t.is_rotary())
            .collect(),
    );
    let block = opened("block");
    let r = vm(&block, Stage::Toolpaths);
    assert_eq!(r.setup_kind, Some(SetupKind::ThreeAxis));
    assert_eq!(names(r.gallery_types()), not_rotary);

    let shaft = opened("shaft");
    let r = vm(&shaft, Stage::Toolpaths);
    assert_eq!(r.setup_kind, Some(SetupKind::Rotary));
    let groups: Vec<_> = r.groups.iter().map(|g| g.id).collect();
    assert_eq!(
        groups,
        [
            GroupId::Gallery(Category::Rotary),
            GroupId::Gallery(Category::Utility),
            GroupId::Calculate,
            GroupId::Show,
            GroupId::View,
            GroupId::Edit,
            GroupId::Job
        ]
    );
    let t = r.gallery_types();
    assert!(
        t.iter()
            .all(|t| t.is_rotary() || *t == ToolpathTypeId::ManualNc)
    );
    assert_eq!(t.len(), 5);

    // `s2` inherits `indexed` through `based_on`.
    let flip = opened("flipside");
    let r = vm_with(&flip, Stage::Toolpaths, &Selection::Setup("s2".to_owned()));
    assert_eq!(r.setup_kind, Some(SetupKind::Indexed));
    assert_eq!(names(r.gallery_types()), not_rotary);
}

#[test]
fn calculate_selected_follows_the_selection() {
    let j = opened("block");
    let r = vm(&j, Stage::Toolpaths);
    assert!(!r.enabled(Command::CalculateSelected));
    let r = vm_with(&j, Stage::Toolpaths, &Selection::Toolpath("t2".into()));
    assert_eq!(r.selected_toolpaths, ["t2"]);
    assert!(r.enabled(Command::CalculateSelected));
    let r = vm_with(&j, Stage::Toolpaths, &Selection::Setup("s1".into()));
    assert!(r.selected_toolpaths.len() > 1);
    assert!(r.enabled(Command::CalculateSelected));
}

#[test]
fn playback_commands_need_a_simulation() {
    let j = opened("block");
    let r = vm(&j, Stage::Simulate);
    assert!(!r.enabled(Command::PlayPause));
    assert!(!r.enabled(Command::StepBack) && !r.enabled(Command::StepForward));
}

#[test]
fn the_roll_commands_need_a_project_but_not_a_free_worker() {
    let none = Jobs::start(|| {});
    let r = vm(&none, Stage::Model);
    assert!(!r.enabled(Command::RollClockwise) && !r.enabled(Command::RollAnticlockwise));
    let j = opened("block");
    for stage in Stage::ALL {
        let r = vm(&j, stage);
        assert!(r.enabled(Command::RollClockwise), "{stage:?}");
        assert!(r.enabled(Command::RollAnticlockwise), "{stage:?}");
    }
    // The turns are quarter turns the two ways, and no other command rolls.
    let quarter = crate::viewport::camera::ROLL_STEP;
    assert_eq!(Command::RollClockwise.roll_turn(), Some(-quarter));
    assert_eq!(Command::RollAnticlockwise.roll_turn(), Some(quarter));
    assert!(Command::Undo.roll_turn().is_none());
}

fn menu_commands(r: &RibbonVm, c: Command) -> Vec<(Command, bool)> {
    r.item(c)
        .menu
        .expect("a menu")
        .into_iter()
        .map(|m| match m.action {
            MenuAction::Run(c) => (c, m.enabled),
            other @ MenuAction::BaseOn(_) => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn new_setup_based_on_offers_the_kinds_the_parent_allows() {
    use SetupKind as K;
    let flip = opened("flipside");
    let r = vm_with(&flip, Stage::Setup, &Selection::Setup("s1".into()));
    assert_eq!(
        menu_commands(&r, Command::NewSetupBasedOn),
        [
            (Command::NewBasedOn(K::Rotary), true),
            (Command::NewBasedOn(K::Indexed), true)
        ]
    );
    assert!(!r.enabled(Command::NewBasedOn(K::ThreeAxis)));
    let item = r.item(Command::NewBasedOn(K::Rotary));
    assert_eq!(item.label, "Rotary Setup");
    assert_eq!(item.tooltip, "New Rotary Setup based on Top");
    let block = opened("block");
    let r = vm(&block, Stage::Setup);
    assert_eq!(
        menu_commands(&r, Command::NewSetupBasedOn),
        [(Command::NewBasedOn(K::ThreeAxis), true)]
    );
    assert!(!r.enabled(Command::NewBasedOn(K::Rotary)));
    // With no project, every kind is listed and none can run.
    let none = Jobs::start(|| {});
    let r = vm(&none, Stage::Setup);
    let m = menu_commands(&r, Command::NewSetupBasedOn);
    assert_eq!(m.len(), 3);
    assert!(m.iter().all(|(_, on)| !on));
}

#[test]
fn base_on_and_detach_follow_the_parent() {
    let flip = opened("flipside");
    // Top is first: nothing to base it on, and no parent to leave.
    let r = vm_with(&flip, Stage::Setup, &Selection::Setup("s1".into()));
    assert!(!r.enabled(Command::BaseOn) && !r.enabled(Command::Detach));
    assert_eq!(r.item(Command::BaseOn).menu, Some(Vec::new()));
    // Bottom is based on Top: Top is listed, ticked, and cannot be chosen
    // again; Detach can run.
    let r = vm_with(&flip, Stage::Setup, &Selection::Setup("s2".into()));
    assert!(r.enabled(Command::Detach) && r.enabled(Command::BaseOn));
    let m = r.item(Command::BaseOn).menu.unwrap();
    assert_eq!(m.len(), 1);
    assert_eq!(m[0].label, "Top");
    assert_eq!(m[0].action, MenuAction::BaseOn("s1".into()));
    assert!(m[0].checked && !m[0].enabled);
    assert_eq!(
        r.item(Command::Detach).tooltip,
        "Copy the values Bottom inherits into it, and base it on no other Setup"
    );
    // A second root rotary Setup can be based on either.
    let mut j = opened("flipside");
    j.add_setup(SetupKind::Rotary, None);
    j.wait();
    let id = j.snapshot.as_ref().unwrap().project.setups[2].id.clone();
    let r = vm_with(&j, Stage::Setup, &Selection::Setup(id));
    assert!(r.enabled(Command::BaseOn) && !r.enabled(Command::Detach));
    let m = r.item(Command::BaseOn).menu.unwrap();
    let labels: Vec<&str> = m.iter().map(|x| x.label.as_str()).collect();
    assert_eq!(labels, ["Top", "Bottom"]);
    assert!(m.iter().all(|x| x.enabled && !x.checked));
}

fn vm_framed(j: &Jobs, stage: Stage, selection: &Selection, frame: PathFrame) -> RibbonVm {
    RibbonVm::new(
        j,
        RibbonCx {
            stage,
            selection,
            playback: &Playback::default(),
            path_frame: frame,
        },
    )
}

/// The machine-axes toggle (#44): only a rotary Setup's toolpaths have two
/// drawings, so it is offered for those, on the Toolpaths and Simulate
/// stages, and shows whether it is on. A running job does not stop it.
#[test]
fn machine_axes_is_a_toggle_for_rotary_setups() {
    let mut shaft = opened("shaft");
    let tp = Selection::Toolpath("t3".into());
    for stage in [Stage::Toolpaths, Stage::Simulate] {
        let r = vm_framed(&shaft, stage, &tp, PathFrame::Part);
        assert!(ids(&r).contains(&"view.machine_axes"), "{stage:?}");
        let item = r.item(Command::MachineAxes);
        assert!(item.enabled && !item.checked);
        assert_eq!(item.label, "Machine axes");
        let on = vm_framed(&shaft, stage, &tp, PathFrame::Machine);
        assert!(on.item(Command::MachineAxes).checked);
    }
    shaft.calculate(CalcTargets::All);
    let r = vm_framed(&shaft, Stage::Toolpaths, &tp, PathFrame::Part);
    assert!(r.enabled(Command::MachineAxes));
    shaft.wait();

    // A 3-axis Setup has one drawing: no toggle on its stages.
    let block = opened("block");
    let r = vm_framed(&block, Stage::Toolpaths, &Selection::None, PathFrame::Part);
    assert!(!ids(&r).contains(&"view.machine_axes"));
    assert!(!r.enabled(Command::MachineAxes));
    assert!(
        r.item(Command::MachineAxes)
            .tooltip
            .contains("rotary Setup")
    );
    // An indexed one neither.
    let flip = opened("flipside");
    let r = vm_framed(
        &flip,
        Stage::Simulate,
        &Selection::Setup("s2".into()),
        PathFrame::Part,
    );
    assert!(!r.enabled(Command::MachineAxes));
}
