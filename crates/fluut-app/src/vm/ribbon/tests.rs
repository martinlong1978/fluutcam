// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::CalcTargets;
use crate::scene::PathFrame;
use crate::session::tests::opened;
use crate::vm::artwork::draw::Tool;
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::height_pick::HeightRow;
use crate::vm::shortcuts::Keymap;
use crate::vm::timeline::Strip;
use std::collections::BTreeSet;

fn vm_with(j: &Jobs, stage: Stage, selection: &Selection) -> RibbonVm {
    RibbonVm::new(
        j,
        RibbonCx {
            stage,
            selection,
            playback: &Playback::default(),
            path_frame: crate::scene::PathFrame::Part,
            view2d: Default::default(),
            display: &Display::default(),
            strip: Strip::default(),
            show_stock: true,
            keys: &Keymap::default(),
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
        (Command::NewSetup(SetupKind::Sheet), "setup.new_sheet"),
        (Command::NewSetupMenu, "setup.new_menu"),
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
        (
            Command::NewBasedOn(SetupKind::Sheet),
            "setup.new_based_on:sheet",
        ),
        (Command::BaseOn, "setup.base_on"),
        (Command::Detach, "setup.detach"),
        (Command::Stock, "setup.stock"),
        (Command::WorkZero, "setup.work_zero"),
        (Command::AddFixtureMenu, "setup.add_fixture_menu"),
        (Command::CalculateSelected, "toolpath.calculate_selected"),
        (Command::Calculate, "toolpath.calculate_all"),
        (Command::Simulate, "simulation.run"),
        (Command::StepBack, "simulation.step_back"),
        (Command::PlayPause, "simulation.play_pause"),
        (Command::StepForward, "simulation.step_forward"),
        (Command::Post, "post.all"),
        (Command::ChoosePost, "post.choose"),
        (Command::Cancel, "job.cancel"),
        (Command::ImportTools, "library.import_tools"),
        (Command::AddToolLibrary, "library.add_tool_library"),
        (Command::ImportPost, "library.import_post"),
        (Command::LibraryTools, "library.tools"),
        (Command::LibraryMachines, "library.machines"),
        (Command::LibraryPosts, "library.posts"),
        (Command::OpenDataFolder, "library.open_data"),
        (Command::RollClockwise, "view.roll_cw"),
        (Command::RollAnticlockwise, "view.roll_ccw"),
        (Command::MachineAxes, "view.machine_axes"),
        (Command::ShowStock, "view.show_stock"),
        (Command::ShowToolpaths, "view.show_toolpaths"),
        (Command::Rename, "selection.rename"),
        (Command::MoveUp, "selection.move_up"),
        (Command::MoveDown, "selection.move_down"),
        (Command::Duplicate, "selection.duplicate"),
        (Command::ToggleEnabled, "toolpath.toggle_enabled"),
        (Command::AddTool, "toolpath.add_tool"),
        (Command::OneTool, "toolpath.one_tool"),
        (Command::Delete, "selection.delete"),
        (Command::AddInlay, "toolpath.add_inlay"),
        (Command::OtherHalf, "inlay.other_half"),
        (Command::ShowFit, "inlay.show_fit"),
        (Command::EditMachine, "setup.edit_machine"),
        (Command::UpdateLinked, "model.update_linked"),
        (Command::ConfirmPicks, "selection.confirm_picks"),
        (Command::PickLower, "toolpath.pick_lower"),
        (Command::PickHeight, "toolpath.pick_height"),
        (Command::PickHeightMenu, "toolpath.pick_height_menu"),
        (
            Command::PickHeightOf(HeightRow::Bottom),
            "toolpath.pick_height:bottom",
        ),
        (
            Command::PickHeightOf(HeightRow::Top),
            "toolpath.pick_height:top",
        ),
        (
            Command::PickHeightOf(HeightRow::Feed),
            "toolpath.pick_height:feed",
        ),
        (
            Command::PickHeightOf(HeightRow::Retract),
            "toolpath.pick_height:retract",
        ),
        (
            Command::PickHeightOf(HeightRow::Clearance),
            "toolpath.pick_height:clearance",
        ),
        (
            Command::UseHeightNumber(HeightRow::Bottom),
            "toolpath.height_number:bottom",
        ),
        (
            Command::UseHeightNumber(HeightRow::Top),
            "toolpath.height_number:top",
        ),
        (
            Command::UseHeightNumber(HeightRow::Feed),
            "toolpath.height_number:feed",
        ),
        (
            Command::UseHeightNumber(HeightRow::Retract),
            "toolpath.height_number:retract",
        ),
        (
            Command::UseHeightNumber(HeightRow::Clearance),
            "toolpath.height_number:clearance",
        ),
        (
            Command::ShowHeight(HeightRow::Bottom),
            "toolpath.height_show:bottom",
        ),
        (
            Command::ShowHeight(HeightRow::Top),
            "toolpath.height_show:top",
        ),
        (
            Command::ShowHeight(HeightRow::Feed),
            "toolpath.height_show:feed",
        ),
        (
            Command::ShowHeight(HeightRow::Retract),
            "toolpath.height_show:retract",
        ),
        (
            Command::ShowHeight(HeightRow::Clearance),
            "toolpath.height_show:clearance",
        ),
        (
            Command::ResetHeight(HeightRow::Bottom),
            "toolpath.height_reset:bottom",
        ),
        (
            Command::ResetHeight(HeightRow::Top),
            "toolpath.height_reset:top",
        ),
        (
            Command::ResetHeight(HeightRow::Feed),
            "toolpath.height_reset:feed",
        ),
        (
            Command::ResetHeight(HeightRow::Retract),
            "toolpath.height_reset:retract",
        ),
        (
            Command::ResetHeight(HeightRow::Clearance),
            "toolpath.height_reset:clearance",
        ),
        (Command::AddToolpathMenu, "toolpath.add_menu"),
        (Command::ToggleBody, "model.toggle_body"),
        (Command::IsolateBody, "model.isolate_body"),
        (Command::ShowAllBodies, "model.show_all_bodies"),
        (Command::Measure, "view.measure"),
        (Command::SectionView, "view.section"),
        (Command::Timeline, "view.timeline"),
        (Command::NewFromTemplate, "template.new_from"),
        (Command::SaveAsTemplate, "template.save_as"),
        (Command::History, "edit.history"),
        (Command::Shortcuts, "view.shortcuts"),
        (Command::RemoveToolLibrary, "library.remove_tool_library"),
        (Command::PlaceArtwork, "artwork.place"),
        (Command::CentreArtwork, "artwork.centre"),
        (Command::TurnArtwork, "artwork.turn_90"),
        (Command::MirrorArtwork, "artwork.mirror"),
        (Command::SelectArtwork, "artwork.select_all"),
        (Command::FlatView, "view.flat"),
        (Command::Grid, "view.grid"),
        (Command::Snap, "view.snap"),
        (Command::Draw(Tool::Rectangle), "draw.rectangle"),
        (Command::Draw(Tool::Circle), "draw.circle"),
        (Command::Draw(Tool::Line), "draw.line"),
        (Command::Draw(Tool::Ellipse), "draw.ellipse"),
        (Command::Draw(Tool::Polygon), "draw.polygon"),
        (Command::Draw(Tool::Star), "draw.star"),
        (Command::Draw(Tool::Slot), "draw.slot"),
    ];
    assert_eq!(
        all.len(),
        pinned.len() + ToolpathTypeId::ALL.len() + FixtureKind::ALL.len()
    );
    for k in FixtureKind::ALL {
        assert_eq!(
            Command::AddFixture(k).id(),
            format!("setup.add_fixture:{}", k.as_str())
        );
    }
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
            "artwork.place",
            "model.reimport",
            "selection.confirm_picks",
            "model.update_linked",
            "model.toggle_body",
            "model.isolate_body",
            "model.show_all_bodies",
            "view.measure",
            "view.section",
            "edit.undo",
            "edit.redo",
            "edit.history",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Setup)),
        [
            "setup.new_3axis",
            "setup.new_sheet",
            "setup.new_rotary",
            "setup.new_indexed",
            "setup.new_based_on",
            "setup.base_on",
            "setup.detach",
            "setup.stock",
            "setup.work_zero",
            "setup.add_fixture_menu",
            "template.new_from",
            "template.save_as",
            "selection.rename",
            "selection.duplicate",
            "toolpath.toggle_enabled",
            "selection.move_up",
            "selection.move_down",
            "selection.delete",
            "edit.undo",
            "edit.redo",
            "edit.history",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Draw)),
        [
            "artwork.place",
            "model.reimport",
            "draw.rectangle",
            "draw.circle",
            "draw.line",
            "draw.ellipse",
            "draw.polygon",
            "draw.star",
            "draw.slot",
            "artwork.centre",
            "artwork.turn_90",
            "artwork.mirror",
            "artwork.select_all",
            "view.flat",
            "view.grid",
            "view.snap",
            "selection.rename",
            "selection.duplicate",
            "model.toggle_body",
            "selection.move_up",
            "selection.move_down",
            "selection.delete",
            "edit.undo",
            "edit.redo",
            "edit.history",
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
            "view.show_stock",
            "view.show_toolpaths",
            "view.timeline",
            "model.toggle_body",
            "model.isolate_body",
            "model.show_all_bodies",
            "edit.undo",
            "edit.redo",
            "edit.history",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Post)),
        [
            "post.all",
            "post.choose",
            "edit.undo",
            "edit.redo",
            "edit.history",
            "job.cancel"
        ]
    );
    assert_eq!(
        ids(&vm(&j, Stage::Library)),
        [
            "library.import_tools",
            "library.add_tool_library",
            "library.remove_tool_library",
            "library.import_post",
            "library.tools",
            "library.machines",
            "setup.edit_machine",
            "library.posts",
            "library.open_data",
            "view.shortcuts",
            "edit.undo",
            "edit.redo",
            "edit.history",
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
            GroupId::Templates,
            GroupId::Selected,
            GroupId::Visibility,
            GroupId::Edit,
            GroupId::Job
        ]
    );
}

#[test]
fn every_command_is_on_a_stage() {
    // Some commands are there on a Sheet only.
    let (none, sheet) = (Jobs::start(|| {}), opened("sheet"));
    let on = Selection::Setup("s1".into());
    // A command in a menu of the ribbon is on its stage too.
    let shown: BTreeSet<_> = Stage::ALL
        .into_iter()
        .flat_map(|s| [vm(&none, s), vm_with(&sheet, s, &on)])
        .flat_map(|r| {
            r.all_commands()
                .into_iter()
                .map(Command::id)
                .collect::<Vec<_>>()
        })
        .collect();
    for c in Command::all() {
        // Groupings of the gallery types and of the kinds of Setup for
        // context menus: the types and the kinds are on the stage.
        // The roll glyphs by the view cube are view navigation, like the cube
        // itself: not ribbon commands.
        if [Command::AddToolpathMenu, Command::NewSetupMenu].contains(&c) || c.roll_turn().is_some()
        {
            continue;
        }
        assert!(shown.contains(c.id()), "{}", c.id());
    }
}

#[test]
fn every_command_of_the_library_tab_runs_with_a_project_open() {
    let j = opened("block");
    let r = vm_with(&j, Stage::Library, &Selection::Setup("s1".into()));
    for c in [
        Command::LibraryTools,
        Command::LibraryMachines,
        Command::LibraryPosts,
    ] {
        assert!(r.enabled(c), "{}", c.id());
    }
    // Nothing is left "coming soon", and nothing to undo in a fresh project.
    for s in Stage::ALL {
        for c in vm_with(&j, s, &Selection::Setup("s1".into())).commands() {
            if matches!(c.command, Command::Undo | Command::Redo) {
                assert!(!c.enabled);
            }
        }
    }
    // With no project they cannot run.
    let none = Jobs::start(|| {});
    let r = vm(&none, Stage::Library);
    for c in [Command::LibraryTools, Command::LibraryPosts] {
        assert!(!r.enabled(c), "{}", c.id());
    }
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
    // A running job disables everything but Cancel, and saving (#266).
    j.calculate(CalcTargets::All);
    let r = vm(&j, Stage::Model);
    assert!(r.enabled(Command::Save) && r.enabled(Command::SaveAs));
    for c in [
        Command::NewProject,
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
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    j.wait();
    let r = vm(&j, Stage::Model);
    assert!(!r.enabled(Command::Reimport) && !r.enabled(Command::NewSetupBasedOn));
    assert!(r.enabled(Command::NewSetup(SetupKind::ThreeAxis)));
    assert!(!r.enabled(Command::Stock));
}

#[test]
fn shortcuts_are_pinned_and_say_cmd_on_macos() {
    let key = |c: Command| {
        let chords = c.default_chords();
        chords.iter().map(|k| k.text_for(false)).collect::<Vec<_>>()
    };
    assert_eq!(key(Command::NewProject), ["Ctrl+N"]);
    assert_eq!(key(Command::SaveAs), ["Ctrl+Shift+S"]);
    assert_eq!(key(Command::ImportModel), ["Ctrl+I"]);
    assert_eq!(key(Command::Undo), ["Ctrl+Z"]);
    assert_eq!(key(Command::PickHeight), ["H"]);
    assert_eq!(key(Command::Redo), ["Ctrl+Y", "Ctrl+Shift+Z"]);
    assert_eq!(
        Command::SaveAs.default_chords()[0].text_for(true),
        "Cmd+Shift+S"
    );
    let all: Vec<_> = Command::all()
        .into_iter()
        .flat_map(Command::default_chords)
        .map(|k| k.text_for(false))
        .collect();
    assert_eq!(all.len(), 19);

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
            GroupId::Templates,
            GroupId::Selected,
            GroupId::Visibility,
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
            other => panic!("{other:?}"),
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
    assert_eq!(m.len(), 4);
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
            view2d: Default::default(),
            display: &Display::default(),
            strip: Strip::default(),
            show_stock: true,
            keys: &Keymap::default(),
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
    // On the toolpath's menus (the Browser's and the viewport's, once)
    // and in its inspector.
    let r = vm_framed(&shaft, Stage::Model, &tp, PathFrame::Machine);
    for viewport in [false, true] {
        let menu = r.context_commands(Target::Toolpath, viewport);
        let n = menu.iter().filter(|c| **c == Command::MachineAxes).count();
        assert_eq!(n, 1, "viewport {viewport}");
    }
    assert!(r.offered(Command::MachineAxes));
    let bg = vm_framed(&shaft, Stage::Model, &Selection::None, PathFrame::Part);
    assert!(
        bg.context_commands(Target::Background, true)
            .contains(&Command::MachineAxes)
    );
    shaft.calculate(CalcTargets::All);
    let r = vm_framed(&shaft, Stage::Toolpaths, &tp, PathFrame::Part);
    assert!(r.enabled(Command::MachineAxes));
    shaft.wait();

    // A 3-axis Setup has one drawing: no toggle on its stages.
    let block = opened("block");
    let r = vm_framed(&block, Stage::Toolpaths, &Selection::None, PathFrame::Part);
    assert!(!ids(&r).contains(&"view.machine_axes"));
    assert!(!r.enabled(Command::MachineAxes) && !r.offered(Command::MachineAxes));
    let tp = Selection::Toolpath("t1".into());
    let r = vm_framed(&block, Stage::Model, &tp, PathFrame::Part);
    assert!(
        !r.context_commands(Target::Toolpath, true)
            .contains(&Command::MachineAxes)
    );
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

/// The timeline toggle (#59): on the Simulate stage for every kind of
/// Setup, pressed while the whole strip shows. It needs a project, and a
/// window with the height; a running job does not stop it.
#[test]
fn the_timeline_is_a_toggle_of_the_simulate_stage() {
    let with = |j: &Jobs, strip: Strip| {
        RibbonVm::new(
            j,
            RibbonCx {
                stage: Stage::Simulate,
                selection: &Selection::None,
                playback: &Playback::default(),
                path_frame: PathFrame::Part,
                view2d: Default::default(),
                display: &Display::default(),
                strip,
                show_stock: true,
                keys: &Keymap::default(),
            },
        )
    };
    let mut strip = Strip::default();
    for name in ["block", "shaft"] {
        let mut j = opened(name);
        let r = with(&j, strip);
        assert!(ids(&r).contains(&"view.timeline"), "{name}");
        let item = r.item(Command::Timeline);
        assert!(item.enabled && item.checked);
        assert_eq!(item.label, "Timeline");
        j.calculate(CalcTargets::All);
        assert!(with(&j, strip).enabled(Command::Timeline));
        j.wait();
    }
    let j = opened("block");
    strip.open = false;
    let item = with(&j, strip).item(Command::Timeline);
    assert!(item.enabled && !item.checked);
    strip = Strip {
        open: true,
        low: true,
    };
    let item = with(&j, strip).item(Command::Timeline);
    assert!(!item.enabled && !item.checked);
    assert!(item.tooltip.contains("too low"), "{}", item.tooltip);
    let none = Jobs::start(|| {});
    assert!(!with(&none, Strip::default()).enabled(Command::Timeline));
}

/// Every ribbon command that acts on a selected object is on that object's
/// context menu, and every entry of a menu is a command of the ribbon (#27).
#[test]
fn every_command_acting_on_a_selection_is_on_its_context_menu() {
    use crate::vm::setup::based_on;
    let j = opened("block");
    let selections = [
        (Target::Setup, Selection::Setup("s1".into())),
        (Target::Toolpath, Selection::Toolpath("t1".into())),
        (
            Target::Face,
            Selection::Face {
                setup: "s1".into(),
                face: "f-pocket_block.1".into(),
            },
        ),
        (Target::Background, Selection::None),
        (Target::Model, Selection::None),
        (Target::Body, Selection::Body("b-494".into())),
    ];
    let kind = SetupKind::ThreeAxis;
    for (target, selection) in &selections {
        assert_eq!(Target::of(selection) == *target, *target != Target::Model);
        let r = vm_with(&j, Stage::Model, selection);
        let on_menu = r.context_commands(*target, true);
        for c in Command::all() {
            if !c.targets().contains(target) {
                continue;
            }
            // A gallery or a kind this Setup cannot hold is not offered.
            let offered = match c {
                Command::AddToolpath(t) => Category::ALL
                    .into_iter()
                    .any(|g| g.types().contains(&t) && g.allowed_in(kind)),
                Command::NewBasedOn(k) => based_on::child_kinds(kind).contains(&k),
                Command::AddFixture(k) => k.fits(kind),
                // Only a rotary Setup's toolpaths have two drawings.
                Command::MachineAxes => kind == SetupKind::Rotary,
                Command::PlaceArtwork
                | Command::SelectArtwork
                | Command::FlatView
                | Command::Grid
                | Command::Snap
                | Command::AddInlay
                | Command::Draw(_) => kind == SetupKind::Sheet,
                _ => true,
            };
            assert_eq!(
                on_menu.contains(&c),
                offered,
                "{} on the {target:?} menu",
                c.id()
            );
        }
        // Whatever a menu lists is in the ribbon, on some stage.
        let in_ribbon: BTreeSet<_> = Stage::ALL
            .into_iter()
            .flat_map(|s| vm_with(&j, s, selection).all_commands())
            .map(Command::id)
            .collect();
        // View navigation is exempt, and the menus of galleries and of the
        // kinds of Setup stand for them.
        let exempt = |c: &Command| {
            c.roll_turn().is_some() || [Command::AddToolpathMenu, Command::NewSetupMenu].contains(c)
        };
        for c in on_menu.iter().filter(|c| !exempt(c)) {
            assert!(
                in_ribbon.contains(c.id()),
                "{} is not in the ribbon",
                c.id()
            );
        }
    }
}

#[test]
fn a_menu_entry_is_the_ribbon_command_itself() {
    let j = opened("block");
    let sel = Selection::Toolpath("t2".into());
    let ribbon = vm_with(&j, Stage::Toolpaths, &sel);
    let other_stage = vm_with(&j, Stage::Post, &sel);
    let menu: Vec<_> = other_stage
        .context_menu(Target::Toolpath, false)
        .into_iter()
        .flatten()
        .collect();
    assert!(menu.len() >= 8);
    for item in &menu {
        let c = ribbon.item(item.command);
        // The same label, tooltip, enabled state and keys.
        assert_eq!(item, &c, "{}", item.command.id());
    }
    // Keys in the tooltip; F2 and Del are plain keys.
    let rename = ribbon.item(Command::Rename);
    assert!(
        rename.tooltip.starts_with("Rename (F2)"),
        "{}",
        rename.tooltip
    );
    let delete = ribbon.item(Command::Delete);
    assert!(
        delete.tooltip.starts_with("Delete (Del)"),
        "{}",
        delete.tooltip
    );
}

#[test]
fn toggling_a_toolpath_says_what_it_will_do() {
    let mut j = opened("block");
    let sel = Selection::Toolpath("t2".into());
    let r = vm_with(&j, Stage::Toolpaths, &sel);
    assert_eq!(r.item(Command::ToggleEnabled).label, "Disable");
    j.edit(crate::jobs::Edit::Model(
        crate::vm::tree::enable_edit(&Selection::of_toolpath("t2"), false).unwrap(),
    ));
    j.wait_snapshot();
    let r = vm_with(&j, Stage::Toolpaths, &sel);
    assert_eq!(r.item(Command::ToggleEnabled).label, "Enable");
    assert!(r.item(Command::ToggleEnabled).enabled);
    // Duplicate copies a Setup too; Disable is for a toolpath only.
    let r = vm_with(&j, Stage::Toolpaths, &Selection::Setup("s1".into()));
    assert!(r.item(Command::Duplicate).enabled);
    assert!(
        r.context_commands(Target::Setup, false)
            .contains(&Command::Duplicate)
    );
    // No toolpath selected: greyed out, and it says why.
    let t = r.item(Command::ToggleEnabled);
    assert!(!t.enabled);
    assert!(
        t.tooltip.ends_with("Select a toolpath first."),
        "{}",
        t.tooltip
    );
}

#[test]
fn a_greyed_out_command_says_why() {
    let j = opened("block");
    let first = vm_with(&j, Stage::Setup, &Selection::Toolpath("t1".into()));
    let up = first.item(Command::MoveUp);
    assert!(!up.enabled);
    assert!(up.tooltip.contains("first in its list"), "{}", up.tooltip);
    assert!(first.item(Command::MoveDown).enabled);
    let last = vm_with(&j, Stage::Setup, &Selection::Toolpath("t3".into()));
    assert!(
        last.item(Command::MoveDown)
            .tooltip
            .contains("last in its list")
    );
    let none = vm_with(&j, Stage::Setup, &Selection::None);
    for c in [
        Command::Rename,
        Command::Duplicate,
        Command::Delete,
        Command::MoveUp,
    ] {
        let i = none.item(c);
        assert!(!i.enabled && i.tooltip.contains("Select a Setup or toolpath"));
    }
    let i = none.item(Command::UpdateLinked);
    assert!(
        !i.enabled && i.tooltip.contains("links no model"),
        "{}",
        i.tooltip
    );
    // Without a project every one of them says so.
    let closed = Jobs::start(|| {});
    let r = vm(&closed, Stage::Setup);
    for c in [
        Command::Stock,
        Command::Delete,
        Command::Calculate,
        Command::Simulate,
    ] {
        let i = r.item(c);
        assert!(i.tooltip.contains("Open a project first."), "{}", i.tooltip);
    }
    // A command that runs has no reason.
    assert_eq!(first.why_not(Command::MoveDown), None);
}

#[test]
fn a_setup_another_is_based_on_cannot_be_deleted_or_moved_past_it() {
    let mut j = opened("block");
    j.add_setup(SetupKind::ThreeAxis, Some("s1"));
    j.wait();
    let r = vm_with(&j, Stage::Setup, &Selection::Setup("s1".into()));
    let del = r.item(Command::Delete);
    assert!(!del.enabled);
    assert!(del.tooltip.contains("based on this one"), "{}", del.tooltip);
    let down = r.item(Command::MoveDown);
    assert!(
        !down.enabled && down.tooltip.contains("based on"),
        "{}",
        down.tooltip
    );
    let child = j.snapshot.as_ref().unwrap().project.setups[1].id.clone();
    let r = vm_with(&j, Stage::Setup, &Selection::Setup(child));
    assert!(r.item(Command::Delete).enabled);
}

#[test]
fn the_add_toolpath_menu_groups_the_types_the_setup_can_hold() {
    let j = opened("block");
    let r = vm_with(&j, Stage::Model, &Selection::Setup("s1".into()));
    let menu = r.item(Command::AddToolpathMenu).menu.unwrap();
    let names: Vec<_> = menu.iter().map(|m| m.label.as_str()).collect();
    // A 3-axis Setup has no rotary types.
    assert_eq!(names, ["2D", "Holes", "3D", "Utility"]);
    let MenuAction::Submenu(items) = &menu[0].action else {
        panic!("{:?}", menu[0]);
    };
    assert_eq!(items.len(), Category::TwoD.types().len());
    assert!(items.iter().all(|i| i.enabled));
}

fn vm_shown(j: &Jobs, selection: &Selection, display: &Display) -> RibbonVm {
    RibbonVm::new(
        j,
        RibbonCx {
            stage: Stage::Model,
            selection,
            playback: &Playback::default(),
            path_frame: PathFrame::Part,
            view2d: Default::default(),
            display,
            strip: Strip::default(),
            show_stock: true,
            keys: &Keymap::default(),
        },
    )
}

/// Showing and hiding bodies (#61): Hide body needs a body (or a face of
/// one) and turns into Show body for a hidden one; Isolate needs another
/// body shown; Show all needs one hidden. A job does not stop them.
#[test]
fn body_visibility_follows_the_selection_and_what_is_hidden() {
    let j = opened("block");
    let none = Display::default();
    let r = vm_shown(&j, &Selection::None, &none);
    assert!(!r.enabled(Command::ToggleBody));
    assert_eq!(
        r.why_not(Command::ToggleBody).as_deref(),
        Some("Select a body or a toolpath in the Browser, or a face or toolpath in the viewport.")
    );
    assert!(!r.enabled(Command::ShowAllBodies));
    let body = Selection::Body("b-494".into());
    let r = vm_shown(&j, &body, &none);
    assert!(r.enabled(Command::ToggleBody));
    assert_eq!(r.label(Command::ToggleBody), "Hide body");
    // The block has one body: nothing else to hide.
    assert!(!r.enabled(Command::IsolateBody));
    assert_eq!(
        r.why_not(Command::IsolateBody).as_deref(),
        Some("The other bodies are hidden already.")
    );
    let hidden = Display {
        hidden: ["b-494".to_owned()].into(),
        ..Display::default()
    };
    let r = vm_shown(&j, &body, &hidden);
    assert_eq!(r.label(Command::ToggleBody), "Show body");
    assert_eq!(r.item(Command::ToggleBody).label, "Show body");
    assert!(r.enabled(Command::ShowAllBodies));
    // A face stands for its body.
    let face = Selection::Face {
        setup: "s1".into(),
        face: "f-494.1".into(),
    };
    let r = vm_shown(&j, &face, &hidden);
    assert_eq!(r.body.as_deref(), Some("b-494"));
    assert_eq!(r.label(Command::ToggleBody), "Show body");
}

/// The same commands for a selected toolpath (#247), and the switch of all.
#[test]
fn toolpath_visibility_follows_the_selection_and_what_is_hidden() {
    let j = opened("block");
    let t1 = Selection::Toolpath("t1".into());
    let none = Display::default();
    let r = vm_shown(&j, &t1, &none);
    assert_eq!(r.label(Command::ToggleBody), "Hide toolpath");
    assert!(r.enabled(Command::ToggleBody) && r.enabled(Command::IsolateBody));
    assert!(!r.enabled(Command::ShowAllBodies));
    assert_eq!(
        r.why_not(Command::ShowAllBodies).as_deref(),
        Some("Nothing is hidden.")
    );
    assert!(r.item(Command::ShowToolpaths).checked);
    // All switched off: the toolpath shows as hidden, and Show all is back.
    let off = Display {
        paths_off: true,
        ..Display::default()
    };
    let r = vm_shown(&j, &t1, &off);
    assert_eq!(r.label(Command::ToggleBody), "Show toolpath");
    assert!(r.enabled(Command::ShowAllBodies) && !r.enabled(Command::IsolateBody));
    assert!(!r.item(Command::ShowToolpaths).checked);
    assert_eq!(
        r.why_not(Command::IsolateBody).as_deref(),
        Some("The other toolpaths are hidden already.")
    );
}

/// Measure and Section view are toggles of the view: on with a project,
/// shown pressed while on, and on the viewport's menu of every object.
#[test]
fn measure_and_section_are_view_toggles() {
    let j = Jobs::start(|| {});
    let none = Display::default();
    let r = vm_shown(&j, &Selection::None, &none);
    assert!(!r.enabled(Command::Measure) && !r.enabled(Command::SectionView));
    let j = opened("block");
    let on = Display {
        measure: Some(Default::default()),
        section: Some(crate::vm::section::SectionState::new(None)),
        ..Display::default()
    };
    let r = vm_shown(&j, &Selection::None, &on);
    assert!(r.enabled(Command::Measure) && r.enabled(Command::SectionView));
    assert!(r.item(Command::Measure).checked);
    assert!(r.item(Command::SectionView).checked);
    assert!(
        !vm_shown(&j, &Selection::None, &none)
            .item(Command::Measure)
            .checked
    );
    for target in Target::ALL {
        let menu = r.context_commands(target, true);
        assert!(menu.contains(&Command::Measure), "{target:?}");
        assert!(menu.contains(&Command::SectionView), "{target:?}");
        // The Browser's menus are of objects, not of the view.
        assert!(
            !r.context_commands(target, false)
                .contains(&Command::Measure)
        );
    }
}

/// A post no one has run has an "untested" badge in the list, with a note
/// that asks for a report (#88); a tested post, and one the library does
/// not have, has none.
#[test]
fn an_untested_post_has_a_badge_and_a_note() {
    let j = opened("block");
    let item = vm(&j, Stage::Post).item(Command::ChoosePost);
    for m in item.menu.as_ref().unwrap() {
        if m.label == "fluut/linuxcnc-4x" {
            // It has cut parts on a machine (#286).
            assert_eq!(m.badge, None);
            continue;
        }
        assert_eq!(m.badge.as_deref(), Some("untested"), "{}", m.label);
        // Whether an interpreter has read them or not, no machine has (#130).
        assert!(
            m.tooltip.contains("no one has told us yet") || m.tooltip.contains("No one has told"),
            "{}",
            m.tooltip
        );
        assert!(m.tooltip.contains("run on a machine"), "{}", m.tooltip);
        assert!(m.tooltip.contains("report how it ran"), "{}", m.tooltip);
    }
    // The list itself says it of the post in use.
    assert!(
        item.tooltip
            .contains("Programs of the post fluut/gcode pass"),
        "{}",
        item.tooltip
    );
    let mut s = Snapshot::clone(j.snapshot.as_ref().unwrap());
    for p in &mut s.posts {
        p.untested = p.id != "fluut/gcode";
    }
    s.project.post = Some("user/gone@1".into());
    let notes: Vec<(String, bool)> = super::post_entries(&s)
        .into_iter()
        .map(|p| (p.label, p.untested.is_some()))
        .collect();
    assert!(notes.contains(&("fluut/gcode (the machine's)".into(), false)));
    assert!(notes.contains(&("fluut/grbl".into(), true)));
    assert!(notes.contains(&("user/gone".into(), false)));
}

/// The list of posts (#69): the machine's first, named as such, then the
/// others; the one in use is ticked. Every place that shows the project's
/// machine or Post has it.
#[test]
fn the_list_of_posts_starts_with_the_machines() {
    use fluut_model::edit::Edit;
    let mut j = opened("block");
    let list = |j: &Jobs| -> Vec<(String, bool, MenuAction)> {
        let item = vm(j, Stage::Post).item(Command::ChoosePost);
        assert!(item.enabled);
        item.menu
            .unwrap()
            .into_iter()
            .map(|m| {
                assert_eq!(m.enabled, !m.checked, "{}", m.label);
                (m.label, m.checked, m.action)
            })
            .collect()
    };
    let l = list(&j);
    assert_eq!(
        l[0],
        (
            "fluut/gcode (the machine's)".into(),
            true,
            MenuAction::UsePost(None)
        )
    );
    let others: Vec<&str> = l[1..].iter().map(|(n, _, _)| n.as_str()).collect();
    assert_eq!(
        others,
        [
            "fluut/centroid",
            "fluut/centroid-4x",
            "fluut/fluidnc",
            "fluut/fluidnc-4x",
            "fluut/grbl",
            "fluut/grblhal",
            "fluut/grblhal-4x",
            "fluut/linuxcnc",
            "fluut/linuxcnc-4x",
            "fluut/mach3",
            "fluut/mach3-4x",
            "fluut/mach4",
            "fluut/mach4-4x",
            "fluut/marlin",
            "fluut/masso",
            "fluut/masso-4x",
            "fluut/pathpilot",
            "fluut/pathpilot-4x",
            "fluut/planetcnc",
            "fluut/reprap",
            "fluut/reprap-4x",
            "fluut/uccnc",
            "fluut/uccnc-4x"
        ]
    );
    assert!(l[1..].iter().all(|(_, on, _)| !on));
    assert_eq!(l[5].2, MenuAction::UsePost(Some("fluut/grbl@1".into())));
    // Chosen: ticked, and the machine's stays at the top.
    j.edit(crate::jobs::Edit::Model(Edit::SetPost(Some(
        "fluut/grbl@1".into(),
    ))));
    assert!(j.wait_snapshot().unwrap().project.post.is_some());
    let l = list(&j);
    assert!(!l[0].1 && l[5].1, "{l:?}");
    for t in [Target::Setup, Target::Background] {
        let menu = vm(&j, Stage::Post).context_menu(t, false);
        assert!(
            menu.iter()
                .flatten()
                .any(|c| c.command == Command::ChoosePost),
            "{t:?}"
        );
    }
}

#[test]
fn the_template_commands_need_a_project_and_save_needs_a_selected_row() {
    let none = Jobs::start(|| {});
    for c in [Command::NewFromTemplate, Command::SaveAsTemplate] {
        assert!(!vm(&none, Stage::Setup).enabled(c), "{}", c.id());
    }
    let j = opened("block");
    let nothing = vm_with(&j, Stage::Setup, &Selection::None);
    assert!(nothing.enabled(Command::NewFromTemplate));
    assert!(!nothing.enabled(Command::SaveAsTemplate));
    assert_eq!(
        nothing.why_not(Command::SaveAsTemplate).as_deref(),
        Some("Select a Setup or toolpath first.")
    );
    for s in [
        Selection::Setup("s1".into()),
        Selection::Toolpath("t1".into()),
    ] {
        let r = vm_with(&j, Stage::Setup, &s);
        assert!(r.enabled(Command::SaveAsTemplate), "{s:?}");
        assert!(r.enabled(Command::NewFromTemplate), "{s:?}");
    }
    // Both are in the ribbon of the Setup and Toolpaths stages.
    for stage in [Stage::Setup, Stage::Toolpaths] {
        let ids: Vec<_> = vm_with(&j, stage, &Selection::None).all_commands();
        assert!(ids.contains(&Command::NewFromTemplate) && ids.contains(&Command::SaveAsTemplate));
    }
}

/// The objects of the audit's follow-ups (#72) have their menus, which the
/// inspector lists too: an edge, the model and a tool library.
#[test]
fn edges_the_model_and_tool_libraries_are_objects() {
    let j = opened("block");
    let edge = Selection::Edge {
        setup: "s1".into(),
        edge: "e-pocket_block.0".into(),
    };
    assert_eq!(Target::of(&edge), Target::Edge);
    assert_eq!(Target::of(&Selection::Model), Target::Model);
    let lib = Selection::ToolLibrary(0);
    assert_eq!(Target::of(&lib), Target::ToolLibrary);
    let r = vm_with(&j, Stage::Library, &edge);
    assert!(
        r.context_commands(Target::Edge, true)
            .contains(&Command::AddToolpathMenu)
    );
    assert!(
        r.context_commands(Target::Model, false)
            .contains(&Command::ImportModel)
    );
    let r = vm_with(&j, Stage::Library, &lib);
    let item = r.item(Command::RemoveToolLibrary);
    assert!(
        item.enabled
            && r.commands()
                .any(|c| c.command == Command::RemoveToolLibrary)
    );
    assert!(
        r.context_commands(Target::ToolLibrary, false)
            .contains(&Command::RemoveToolLibrary)
    );
    let none = vm_with(&j, Stage::Library, &Selection::None).item(Command::RemoveToolLibrary);
    assert!(!none.enabled);
    assert!(
        none.tooltip.contains("Select a tool library"),
        "{}",
        none.tooltip
    );
}

/// Move up, Move down and Detach change the object, so its menu, which the
/// inspector lists too, has them (#72).
#[test]
fn the_menu_moves_and_detaches() {
    let j = opened("block");
    let r = vm_with(&j, Stage::Setup, &Selection::Setup("s1".into()));
    for target in [Target::Setup, Target::Toolpath] {
        let c = r.context_commands(target, false);
        assert!(c.contains(&Command::MoveUp) && c.contains(&Command::MoveDown));
    }
    assert!(
        r.context_commands(Target::Setup, false)
            .contains(&Command::Detach)
    );
}

/// Add fixture (#129): a menu of the kinds the Setup can have, on the Setup
/// stage, the menus and the inspector. A job does not stop it.
#[test]
fn add_fixture_offers_the_kinds_the_setup_can_have() {
    use FixtureKind as F;
    let kinds = |r: &RibbonVm| {
        let mut out = Vec::new();
        let item = r.item(Command::AddFixtureMenu);
        super::menu_commands(item.menu.as_deref().unwrap_or_default(), &mut out);
        out
    };
    let mut block = opened("block");
    let sel = Selection::Setup("s1".into());
    let r = vm_with(&block, Stage::Setup, &sel);
    assert!(ids(&r).contains(&"setup.add_fixture_menu"));
    assert_eq!(kinds(&r), [F::Clamp, F::Vise].map(Command::AddFixture));
    assert_eq!(r.item(Command::AddFixture(F::Vise)).label, "Add vise");
    let chuck = r.item(Command::AddFixture(F::Chuck));
    assert!(!chuck.enabled && !r.offered(Command::AddFixture(F::Chuck)));
    assert!(
        chuck.tooltip.contains("rotary or indexed"),
        "{}",
        chuck.tooltip
    );
    assert!(
        r.context_commands(Target::Setup, false)
            .contains(&Command::AddFixtureMenu)
    );
    block.calculate(CalcTargets::All);
    let r = vm_with(&block, Stage::Setup, &sel);
    assert!(r.enabled(Command::AddFixture(F::Clamp)));
    block.wait();
    for name in ["shaft", "flipside"] {
        let j = opened(name);
        let r = vm_with(&j, Stage::Setup, &Selection::None);
        assert_eq!(kinds(&r), F::ALL.map(Command::AddFixture), "{name}");
    }
    let none = Jobs::start(|| {});
    let item = vm(&none, Stage::Setup).item(Command::AddFixtureMenu);
    assert!(!item.enabled && item.tooltip.contains("Open a project"));
}

/// Every kind of Setup is made from the menu of the view and of the Model
/// row too, with the commands of the ribbon (#27, #136).
#[test]
fn new_setup_is_in_the_menus_with_every_kind() {
    let j = opened("block");
    let r = vm(&j, Stage::Setup);
    let kinds = SetupKind::ALL.map(|k| (Command::NewSetup(k), true));
    assert_eq!(menu_commands(&r, Command::NewSetupMenu), kinds);
    for t in [Target::Model, Target::Background] {
        for viewport in [true, false] {
            let menu = r.context_menu(t, viewport).concat();
            let there = menu.iter().any(|c| c.command == Command::NewSetupMenu);
            assert!(there, "{t:?}");
        }
    }
}

fn artwork(ids: &[&str]) -> Selection {
    let ids = ids.iter().map(|x| (*x).to_owned()).collect();
    ArtworkSel::several(Some("s1"), ids).into()
}

/// What acts on artwork is on its menu and in the ribbon, and the inspector
/// has a part of the menu (#137).
#[test]
fn every_command_for_artwork_is_on_its_menu() {
    let j = opened("sheet");
    let r = vm_with(&j, Stage::Model, &artwork(&["a1"]));
    let on_menu = r.context_commands(Target::Artwork, false);
    for c in Command::all() {
        let fits = match c {
            Command::AddToolpath(t) => t.allowed_setups().contains(&SetupKind::Sheet),
            _ => true,
        };
        assert_eq!(
            on_menu.contains(&c),
            c.targets().contains(&Target::Artwork) && fits,
            "{}",
            c.id()
        );
    }
}

#[test]
fn commands_on_artwork_say_why_they_cannot_run() {
    let j = opened("sheet");
    let r = vm_with(&j, Stage::Model, &artwork(&["a2"]));
    for c in [
        Command::Rename,
        Command::ToggleBody,
        Command::MoveUp,
        Command::MoveDown,
        Command::Delete,
        Command::Reimport,
        Command::CalculateSelected,
        Command::CentreArtwork,
        Command::TurnArtwork,
        Command::MirrorArtwork,
        Command::SelectArtwork,
    ] {
        assert!(r.enabled(c), "{}", c.id());
        assert_eq!(r.why_not(c), None);
    }
    // The toolpaths that cut it.
    assert_eq!(r.selected_toolpaths, ["t1"]);
    assert_eq!(r.label(Command::ToggleBody), "Hide");
    assert!(r.enabled(Command::Duplicate) && !r.enabled(Command::SaveAsTemplate));

    let two = vm_with(&j, Stage::Model, &artwork(&["a1", "a2"]));
    assert!(two.enabled(Command::ToggleBody) && two.enabled(Command::Delete));
    assert_eq!(two.selected_toolpaths, ["t1", "t3"]);
    for c in [Command::Rename, Command::MoveUp] {
        assert_eq!(two.why_not(c).unwrap(), "Select one artwork only.");
    }

    let curves = ["e-g1.2.0".to_owned()].into();
    let inside = ArtworkSel::curves(Some("s1"), "a2", curves).into();
    let r = vm_with(&j, Stage::Model, &inside);
    for c in [
        Command::Rename,
        Command::ToggleBody,
        Command::Delete,
        Command::MirrorArtwork,
    ] {
        assert!(!r.enabled(c), "{}", c.id());
        assert!(r.why_not(c).unwrap().contains("Press Esc"), "{}", c.id());
    }
    let nowhere = ArtworkSel::whole(None, "a2").into();
    let r = vm_with(&j, Stage::Model, &nowhere);
    assert!(r.why_not(Command::ToggleBody).unwrap().contains("no Sheet"));
    assert!(r.enabled(Command::Rename));
    // Without artwork, and on another kind of Setup.
    let r = vm_with(&j, Stage::Draw, &Selection::Setup("s1".into()));
    let why = |r: &RibbonVm, c| r.why_not(c).unwrap();
    assert_eq!(why(&r, Command::TurnArtwork), "Select artwork first.");
    assert!(r.enabled(Command::SelectArtwork));
    let j = opened("block");
    let r = vm_with(&j, Stage::Draw, &Selection::None);
    for c in [Command::SelectArtwork, Command::PlaceArtwork] {
        assert_eq!(why(&r, c), "Select a Sheet first.");
    }
}

/// Several artworks go to the middle by the box round them, so there must be
/// one, and a sheet with a size.
#[test]
fn centre_is_grey_when_it_would_do_nothing() {
    let mut j = opened("sheet");
    let whole = j.snapshot.clone().unwrap();
    let why = |j: &Jobs, ids: &[&str]| {
        let r = vm_with(j, Stage::Draw, &artwork(ids));
        let why = r.why_not(Command::CentreArtwork);
        assert_eq!(r.enabled(Command::CentreArtwork), why.is_none());
        assert!(r.enabled(Command::TurnArtwork));
        why
    };
    assert_eq!(why(&j, &["a1", "a2"]), None);

    let mut s = (*whole).clone();
    s.lying.clear();
    j.snapshot = Some(s.into());
    let text = "None of the selected artwork has curves to centre.";
    assert_eq!(why(&j, &["a1", "a2"]).as_deref(), Some(text));
    assert_eq!(why(&j, &["a1"]), None, "its anchor goes to the middle");

    let mut s = (*whole).clone();
    std::sync::Arc::make_mut(&mut s.project.setups[0]).sheet = None;
    j.snapshot = Some(s.into());
    let text = "Type the width, length and thickness of the Sheet first.";
    assert_eq!(why(&j, &["a1", "a2"]).as_deref(), Some(text));
}

/// While a job runs, artwork can be moved: the worker makes the edits after
/// it.
#[test]
fn a_job_does_not_stop_the_commands_for_artwork() {
    let mut j = opened("sheet");
    j.calculate(CalcTargets::All);
    let r = vm_with(&j, Stage::Draw, &artwork(&["a1"]));
    for c in super::draw::COMMANDS {
        // An import is a job itself, and the grid needs the 2D view.
        let not = matches!(c, Command::PlaceArtwork | Command::Grid | Command::Snap);
        assert_eq!(r.enabled(c), !not, "{}", c.id());
    }
    let why = r.why_not(Command::PlaceArtwork).unwrap();
    assert_eq!(why, crate::text::tr("why-busy"));
    j.wait();
}

/// Which toolpaths can have one more tool, and which one tool again (#144).
#[test]
fn the_commands_for_tools_follow_the_selected_toolpath() {
    let can = |r: &RibbonVm| {
        let c = [Command::AddTool, Command::OneTool];
        (c.map(|c| r.enabled(c)), c.map(|c| r.offered(c)))
    };
    let t = |id: &str| Selection::Toolpath(id.into());
    let why = |r: &RibbonVm, c| r.why_not(c).unwrap();
    let mut j = opened("block");
    let r = vm_with(&j, Stage::Toolpaths, &t("t1"));
    assert_eq!(can(&r), ([true, false], [true, true]));
    assert_eq!(why(&r, Command::OneTool), "The toolpath has one tool.");
    // A type that works with one tool: not on its menu, and not in the
    // inspector. The ribbon says why.
    let r = vm_with(&j, Stage::Toolpaths, &t("t3"));
    assert_eq!(can(&r), ([false, false], [false, false]));
    let one = "This type of toolpath works with one tool.";
    assert_eq!(why(&r, Command::AddTool), one);
    assert!(!(r.context_commands(Target::Toolpath, true)).contains(&Command::AddTool));
    let r = vm_with(&j, Stage::Toolpaths, &Selection::Setup("s1".into()));
    assert_eq!(why(&r, Command::AddTool), "Select a toolpath first.");
    // It is an edit: a job does not stop it.
    j.calculate(CalcTargets::All);
    assert!(vm_with(&j, Stage::Post, &t("t1")).enabled(Command::AddTool));
    j.wait();
    // Without a tool there is none to put first.
    let e = fluut_model::edit::Edit::set_toolpath_field("t1", "tool", None);
    j.edit(crate::jobs::Edit::Model(e));
    j.wait_snapshot();
    let r = vm_with(&j, Stage::Toolpaths, &t("t1"));
    let first = "Choose a tool for the toolpath first.";
    assert_eq!(why(&r, Command::AddTool), first);

    let j = crate::session::tests::plans::planned(crate::session::tests::plans::TWO);
    let r = vm_with(&j, Stage::Toolpaths, &t("t1"));
    assert_eq!(can(&r), ([true, true], [true, true]));
}

/// A V-carving gets tools for its flat areas with the same commands (#146).
#[test]
fn the_commands_for_tools_act_on_a_v_carving() {
    let t = Selection::Toolpath("t1".into());
    let mut j = opened("vcarve");
    let can = |j: &Jobs| {
        let r = vm_with(j, Stage::Toolpaths, &t);
        [Command::AddTool, Command::OneTool].map(|c| (r.enabled(c), r.offered(c)))
    };
    assert_eq!(can(&j), [(true, true), (false, true)]);
    let s = j.snapshot.clone().unwrap();
    let add = crate::vm::tool_list::ToolAct::Add;
    j.edit(crate::change::tools(&s, "t1", add).unwrap());
    j.wait_snapshot().unwrap();
    assert_eq!(can(&j), [(true, true), (true, true)]);
}

#[test]
fn the_draw_commands_are_in_the_ribbon_and_the_menu_of_a_sheet() {
    let j = opened("sheet");
    let at = vm_with(&j, Stage::Draw, &Selection::Setup("s1".into()));
    let ribbon = at.all_commands();
    let menu = at.context_commands(Target::Background, true);
    for t in Tool::ALL {
        let c = Command::Draw(t);
        assert!(ribbon.contains(&c) && menu.contains(&c), "{t:?}");
        assert!(at.item(c).enabled, "{t:?}");
    }
    let keys = |t| Command::Draw(t).default_chords().len();
    assert_eq!(
        Tool::ALL.map(keys),
        [1, 1, 1, 0, 0, 0, 0],
        "R, C and L alone"
    );
    // Not on a block.
    let j = opened("block");
    let at = vm_with(&j, Stage::Draw, &Selection::Setup("s1".into()));
    assert!(!at.item(Command::Draw(Tool::Circle)).enabled);
    let why = at.why_not(Command::Draw(Tool::Circle));
    assert_eq!(why, Some(crate::text::tr("why-not-a-sheet")));
}

/// What acts on a half of an inlay is on its menu and in the ribbon (#147).
#[test]
fn every_command_for_an_inlay_is_on_its_menu() {
    use fluut_model::project::Half;
    let j = opened("inlay");
    let half = Selection::half("i1", Half::Plug);
    assert_eq!(Target::of(&half), Target::Inlay);
    let r = vm_with(&j, Stage::Model, &half);
    let in_ribbon: BTreeSet<_> = Stage::ALL
        .into_iter()
        .flat_map(|s| vm_with(&j, s, &half).all_commands())
        .map(Command::id)
        .collect();
    for c in Command::all() {
        let acts = c.targets().contains(&Target::Inlay);
        let on_menu = |viewport| r.context_commands(Target::Inlay, viewport).contains(&c);
        assert_eq!(on_menu(false), acts, "{}", c.id());
        // The viewport adds how it looks.
        assert!(on_menu(true) || !acts, "{}", c.id());
        assert!(!acts || in_ribbon.contains(c.id()), "{}", c.id());
        assert!(
            !acts || r.enabled(c) || r.why_not(c).is_some(),
            "{}",
            c.id()
        );
    }
    for c in [Command::OtherHalf, Command::ShowFit, Command::Delete] {
        assert!(r.enabled(c), "{}", c.id());
    }
    // Without a half, or without a Sheet, they say why not.
    let on = Selection::Setup("s1".into());
    let sheet = vm_with(&j, Stage::Model, &on);
    assert!(sheet.enabled(Command::AddInlay));
    for c in [Command::OtherHalf, Command::ShowFit] {
        assert!(!sheet.enabled(c) && sheet.why_not(c).is_some());
    }
    let block = opened("block");
    let r = vm_with(&block, Stage::Toolpaths, &on);
    assert!(!r.enabled(Command::AddInlay) && r.why_not(Command::AddInlay).is_some());
}
