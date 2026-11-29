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
