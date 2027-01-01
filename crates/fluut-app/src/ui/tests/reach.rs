// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every command where a user looks for it (#27): the ribbon's Selected
//! group, the context menus of the Browser and the viewport, and the
//! inspector's menu, all the same commands.

use super::editing::{click_menu, newer};
use super::inspector_menu::open_more;
use super::*;
use crate::jobs::CalcTargets;
use crate::session::ToolpathStatus;
use egui::accesskit::Role;
use fluut_core::Session;
use fluut_model::ToolpathTypeId;
use fluut_model::project::SetupKind;

fn block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    h
}

fn buttons(h: &Harness<'static, State>, label: &str) -> usize {
    h.query_all_by_role_and_label(Role::Button, label).count()
}

fn right_click(h: &mut Harness<'static, State>, at: egui::Pos2) {
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
}

#[test]
fn the_selected_group_of_the_ribbon_acts_on_the_selection() {
    let mut h = block();
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Toolpath("t2".into());
    h.run_steps(2);
    let r = snapshot(&mut h).revision;
    h.get_all_by_role_and_label(Role::Button, "Disable")
        .next()
        .unwrap()
        .click();
    newer(&mut h, r);
    let s = snapshot(&mut h);
    assert!(!s.project.toolpath("t2").unwrap().1.is_enabled());
    // The same button now says Enable.
    h.get_all_by_role_and_label(Role::Button, "Enable")
        .next()
        .unwrap();
    // Rename starts the row's name box, as F2 does.
    h.get_all_by_role_and_label(Role::Button, "Rename")
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(app(&mut h).ui.renaming.is_some());
}

#[test]
fn a_row_menu_and_the_inspector_offer_the_same_commands() {
    let mut h = block();
    stage(&mut h, "MODEL");
    h.get_all_by_label("Cut out")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    // Right click selects the row. That the inspector's menu has the same
    // commands: `inspector_menu`.
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t3".into()));
    for label in [
        "Calculate selected",
        "Simulate",
        "Rename",
        "Duplicate",
        "Disable",
        "Delete",
        "Move up",
        "Move down",
    ] {
        assert!(buttons(&h, label) >= 1, "{label}");
    }
    // Move down is greyed out on the last toolpath, with its reason.
    let down = h
        .get_all_by_role_and_label(Role::Button, "Move down")
        .max_by(|a, b| a.rect().width().total_cmp(&b.rect().width()))
        .unwrap();
    assert!(down.accesskit_node().is_disabled());
    // Calculate from the menu runs the same command as the ribbon.
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Calculate selected");
    newer(&mut h, r);
}

#[test]
fn the_model_menu_has_the_import_commands() {
    let mut h = block();
    h.get_all_by_label("Model")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    for label in ["Import model", "Re-import", "Update linked model"] {
        assert!(buttons(&h, label) >= 1, "{label}");
    }
    // Nothing is linked, so Update is greyed out.
    let update = h
        .get_all_by_role_and_label(Role::Button, "Update linked model")
        .last()
        .unwrap();
    assert!(update.accesskit_node().is_disabled());
}

#[test]
fn the_viewport_background_menu_has_the_project_and_view_commands() {
    let mut h = block();
    app(&mut h).ui.selection = Selection::None;
    h.run_steps(2);
    let rect = h.get_by_label("3-D viewport").rect();
    right_click(&mut h, rect.left_top() + egui::vec2(60.0, 200.0));
    for label in [
        "Calculate all",
        "Simulate",
        "Post",
        "Stock",
        "Work zero",
        "Roll clockwise",
        "Roll anticlockwise",
    ] {
        assert!(buttons(&h, label) >= 1, "{label}");
    }
    // The galleries are a submenu of the menu.
    h.get_all_by_label_contains("Add toolpath")
        .next()
        .expect("a submenu");
    // A toolpath's commands are not on the background's menu.
    assert_eq!(buttons(&h, "Duplicate"), 0);
}

#[test]
fn a_toolpath_added_from_a_picked_face_holds_the_face() {
    let mut h = block();
    stage(&mut h, "TOOLPATHS");
    let face = {
        let s = snapshot(&mut h);
        let scene = s.scenes.get("s1").unwrap();
        let i = scene
            .face_geom
            .iter()
            .position(|g| {
                matches!(g, crate::scene::FaceGeom::Plane { normal, .. } if normal[2].abs() > 0.99)
            })
            .unwrap();
        scene.faces[i].clone()
    };
    app(&mut h).ui.selection = Selection::Face {
        setup: "s1".into(),
        face: face.clone(),
    };
    h.run_steps(2);
    let before = snapshot(&mut h).project.setups[0].toolpaths.len();
    h.get_by_role_and_label(Role::Button, "2D pocket").click();
    settle(&mut h);
    let s = snapshot(&mut h);
    let t = &s.project.setups[0].toolpaths;
    assert_eq!(t.len(), before + 1);
    assert_eq!(
        crate::vm::pick::selected(&s, &t[before].id, "geometry.drive_faces"),
        [fluut_model::Sel::Face(face)]
    );
}

#[test]
fn a_selected_edge_has_the_menu_and_the_inspector_of_a_pick() {
    let mut h = block();
    let edge = snapshot(&mut h).scenes.get("s1").unwrap().edge_ids[0].clone();
    app(&mut h).ui.selection = Selection::Edge {
        setup: "s1".into(),
        edge,
    };
    stage(&mut h, "MODEL");
    h.run_steps(2);
    open_more(&mut h);
    assert!(h.query_all_by_label_contains("Add toolpath").count() >= 1);
    assert!(buttons(&h, "Calculate selected") >= 1);
}

#[test]
fn the_model_row_selects_the_model_and_the_inspector_lists_its_commands() {
    let mut h = block();
    stage(&mut h, "SETUP");
    h.get_by_label("Model").click();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Model);
    open_more(&mut h);
    for label in ["Import model", "Re-import", "Update linked model"] {
        assert!(buttons(&h, label) >= 1, "{label}");
    }
}

#[test]
fn a_tool_library_is_selected_and_removed_from_its_menu() {
    let mut h = block();
    let r = snapshot(&mut h).revision;
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(
        fluut_model::edit::Edit::SetToolLibraries(vec!["shop.tools.toml".into()]),
    ));
    newer(&mut h, r);
    h.run_steps(2);
    stage(&mut h, "MODEL");
    h.get_by_label("shop.tools.toml").click_secondary();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::ToolLibrary(0));
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Remove tool library");
    newer(&mut h, r);
    assert!(snapshot(&mut h).project.tool_libraries.is_empty());
}

/// Picks that may mean something else since the model file changed (#178):
/// the toolpath is broken until the user confirms them, from the inspector,
/// the menu or the ribbon.
#[test]
fn unproven_picks_are_confirmed_where_the_toolpath_is() {
    let d = temp("confirm_picks");
    let dxf = |x: f64| {
        format!(
            "0\nSECTION\n2\nENTITIES\n0\nCIRCLE\n8\nPart\n10\n{x}\n20\n30\n40\n9\n0\nENDSEC\n0\nEOF\n"
        )
    };
    std::fs::write(d.join("a.dxf"), dxf(20.0)).unwrap();
    let file = d.join("p.fluut");
    let mut s =
        Session::new_project(&file, DisplayUnit::Mm, fluut_core::ops::MACHINE_THREE_AXIS).unwrap();
    s.import_model(&d.join("a.dxf")).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Top").unwrap();
    let t = s
        .add_toolpath("s1", ToolpathTypeId::Contour2d, "Ring")
        .unwrap();
    s.apply(fluut_model::edit::Edit::set_toolpath_field(
        &t,
        "geometry.drive_curves",
        Some("[{ edge = \"e-g1.1.0\" }]"),
    ))
    .unwrap();
    s.save().unwrap();
    s.close();
    std::fs::write(d.join("a.dxf"), dxf(25.0)).unwrap();

    let mut h = harness();
    h.step();
    open(&mut h, file);
    stage(&mut h, "MODEL");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(2);
    // The Setup has no picks of its own: only the ribbon has the command.
    assert_eq!(buttons(&h, "Confirm picks"), 1);
    app(&mut h).ui.selection = Selection::Toolpath(t.clone());
    h.run_steps(2);
    let broken = |h: &mut Harness<'static, State>| {
        let s = snapshot(h);
        let told = |d: &fluut_model::Diagnostic| d.code == "model.pick.unproven";
        let said = s.diagnostics[&t].iter().any(told);
        assert_eq!(said, s.status[&t] == ToolpathStatus::Broken);
        said
    };
    assert!(broken(&mut h));
    assert_eq!(buttons(&h, "Confirm picks"), 2, "ribbon and inspector");
    // In sight under the name, not only in the menu (#227).
    h.get_all_by_label("Ring").next().unwrap().click_secondary();
    h.run_steps(3);
    assert_eq!(buttons(&h, "Confirm picks"), 3, "and the menu");
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Confirm picks");
    newer(&mut h, r);
    assert!(!broken(&mut h));
    // One undo step.
    let r = snapshot(&mut h).revision;
    assert_eq!(
        snapshot(&mut h).undo_label.as_deref(),
        Some("Confirm picks")
    );
    app(&mut h).jobs.undo();
    newer(&mut h, r);
    assert!(broken(&mut h));
}

/// A rib that stands over lower ground beside a floor (#238): its message
/// offers the faces there, from the inspector, the menu or the ribbon.
#[test]
fn lower_faces_are_picked_where_the_toolpath_is() {
    const FACES: &str = "geometry.drive_faces";
    // The floor is the top of the block, and the pocket is a hole in it.
    const TOP: &str = "f-494.5";
    let d = temp("pick_lower");
    let from = project("block");
    let dir = from.parent().unwrap();
    std::fs::create_dir(d.join("tools")).unwrap();
    for f in ["block.step", "tools/shop.toml"] {
        std::fs::copy(dir.join(f), d.join(f)).unwrap();
    }
    let text = std::fs::read_to_string(&from).unwrap();
    let text = text
        .replace("margin = [5, 5, 0]", "margin = [5, 5, 4]")
        .replacen("f-494.10", TOP, 1);
    let file = d.join("block.fluut");
    std::fs::write(&file, text).unwrap();

    let mut h = harness();
    h.step();
    open(&mut h, file);
    stage(&mut h, "TOOLPATHS");
    let id = "t1".to_owned();
    app(&mut h).ui.selection = Selection::Toolpath(id.clone());
    h.run_steps(2);
    assert_eq!(buttons(&h, "Pick lower faces"), 1, "the ribbon, greyed out");
    app(&mut h)
        .jobs
        .calculate(CalcTargets::Toolpaths(vec![id.clone()]));
    let rib = |h: &mut Harness<'static, State>| -> Vec<String> {
        let s = snapshot(h);
        let of = s.diagnostics("t1").iter();
        of.flat_map(|d| d.marks.faces.clone()).collect()
    };
    wait_for(&mut h, "the rib", |h| !rib(h).is_empty());
    h.run_steps(2);
    assert_eq!(buttons(&h, "Pick lower faces"), 2, "ribbon and inspector");
    let named = rib(&mut h);
    h.get_all_by_label("Pocket")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    assert_eq!(buttons(&h, "Pick lower faces"), 3, "and the menu");
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Pick lower faces");
    newer(&mut h, r);
    let picked = |h: &mut Harness<'static, State>| -> Vec<String> {
        let s = snapshot(h);
        let all = crate::vm::pick::selected(&s, "t1", FACES);
        all.iter().map(|s| s.id().to_owned()).collect()
    };
    let now = picked(&mut h);
    assert!(
        now.iter().any(|f| f == TOP) && now.len() == 1 + named.len(),
        "{now:?}"
    );
    assert!(named.iter().all(|f| now.contains(f)));
    // One undo step.
    let r = snapshot(&mut h).revision;
    app(&mut h).jobs.undo();
    newer(&mut h, r);
    assert_eq!(picked(&mut h), [TOP]);
}

#[test]
fn the_height_commands_are_in_every_place() {
    let mut h = block();
    stage(&mut h, "TOOLPATHS");
    app(&mut h).ui.select_toolpath("t3");
    h.run_steps(3);
    // The ribbon's Selected group, and H.
    assert!(buttons(&h, "Pick height") >= 1);
    h.key_press(egui::Key::H);
    h.run_steps(3);
    let mode = app(&mut h).ui.pick.clone().unwrap();
    assert_eq!(mode.path, "heights.bottom");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
    // The menu of the row.
    let row = h.get_all_by_label("Cut out").next().unwrap();
    row.click_secondary();
    h.run_steps(3);
    // The submenu of the row's menu.
    assert_eq!(buttons(&h, "Pick height ›"), 1);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // The menu of a row of the inspector: this one and no other.
    app(&mut h).ui.inspector_tab = 2;
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "More commands for Top")
        .click();
    h.run_steps(3);
    for label in [
        "Use the number only: Top",
        "Show on the model: Top",
        "Reset height: Top",
    ] {
        h.get_by_role_and_label(Role::Button, label);
    }
    // Nothing is tied yet, and Top has its default.
    let number = h.get_by_role_and_label(Role::Button, "Use the number only: Top");
    assert!(number.accesskit_node().is_disabled());
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    // The palette has each row.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("pick height".to_owned()));
    h.run_steps(3);
    for row in ["Bottom", "Top", "Feed"] {
        let label = format!("Pick height: {row}");
        assert!(
            h.query_all_by_label_contains(&label).next().is_some(),
            "{row}"
        );
    }
}

#[test]
fn a_rotary_setup_greys_the_height_pick_and_says_why() {
    let mut h = block();
    stage(&mut h, "SETUP");
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(3);
    // A rotary kind needs a project machine with a rotary axis (#95).
    for (row, value) in [
        ("Project machine", "Generic router with rotary axis"),
        ("Kind", "Rotary"),
    ] {
        let r = snapshot(&mut h).revision;
        super::editing::choose(&mut h, row, value);
        newer(&mut h, r);
    }
    stage(&mut h, "TOOLPATHS");
    app(&mut h).ui.select_toolpath("t3");
    h.run_steps(3);
    h.key_press(egui::Key::H);
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
    let pick = h
        .get_all_by_role_and_label(Role::Button, "Pick height")
        .next();
    assert!(pick.unwrap().accesskit_node().is_disabled());
    let s = snapshot(&mut h);
    assert!(!s.pick_sources.contains_key("s1"));
}

#[test]
fn a_toolpath_of_a_sheet_has_no_height_pick() {
    let mut h = harness();
    h.step();
    open(&mut h, super::lock::copy_of("sheet", "height_sheet"));
    h.run_steps(2);
    let s = snapshot(&mut h);
    let id = s.project.setups[0].toolpaths[0].id.clone();
    app(&mut h).ui.select_toolpath(&id);
    app(&mut h).ui.inspector_tab = 2;
    h.run_steps(3);
    assert_eq!(buttons(&h, "Pick height"), 0);
    assert_eq!(buttons(&h, "Pick"), 0);
    h.key_press(egui::Key::H);
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
}
