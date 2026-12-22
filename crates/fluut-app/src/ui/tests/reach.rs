// SPDX-License-Identifier: MIT OR Apache-2.0

//! Every command where a user looks for it (#27): the ribbon's Selected
//! group, the context menus of the Browser and the viewport, and the
//! inspector's buttons, all the same commands.

use super::editing::{click_menu, newer};
use super::*;
use egui::accesskit::Role;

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
    // Right click selects the row.
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t3".into()));
    for label in [
        "Calculate selected",
        "Simulate",
        "Rename",
        "Duplicate",
        "Disable",
        "Delete",
    ] {
        assert!(buttons(&h, label) >= 2, "{label} on the menu and inspector");
    }
    // Moving is for the menu and the ribbon: the inspector has no buttons.
    for label in ["Move up", "Move down"] {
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
    assert!(h.query_all_by_label_contains("Add toolpath").count() >= 1);
    assert!(buttons(&h, "Calculate selected") >= 1);
}

#[test]
fn the_model_row_selects_the_model_and_the_inspector_has_its_commands() {
    let mut h = block();
    stage(&mut h, "SETUP");
    h.get_by_label("Model").click();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Model);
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
