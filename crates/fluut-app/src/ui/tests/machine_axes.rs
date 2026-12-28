// SPDX-License-Identifier: MIT OR Apache-2.0

//! How rotary toolpaths are drawn (#44): wrapped round the part by
//! default, in machine axes as an option. One command, offered in the
//! ribbon, the toolpath's inspector, its Browser context menu and the
//! viewport's context menu.

use super::*;
use crate::scene::PathFrame;
use egui::accesskit::Role;

fn frame(h: &mut Harness<'static, State>) -> PathFrame {
    app(h).ui.path_frame
}

/// The shaft opened with "Large diameter" (`t3`) selected.
fn shaft() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("shaft"));
    h.get_by_label("Large diameter").click();
    h.run_steps(2);
    h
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
fn the_ribbon_and_the_inspector_switch_the_drawing() {
    let mut h = shaft();
    assert_eq!(frame(&mut h), PathFrame::Part);
    stage(&mut h, "TOOLPATHS");
    h.get_by_role_and_label(Role::Button, "Machine axes")
        .click();
    h.run_steps(2);
    assert_eq!(frame(&mut h), PathFrame::Machine);
    // The check box in the inspector's menu shows it, and turns it off
    // again.
    super::inspector_menu::open_more(&mut h);
    h.get_by_role_and_label(Role::CheckBox, "Machine axes")
        .click();
    h.run_steps(2);
    assert_eq!(frame(&mut h), PathFrame::Part);
    // The Simulate stage has it too.
    stage(&mut h, "SIMULATE");
    h.get_by_role_and_label(Role::Button, "Machine axes")
        .click();
    h.run_steps(2);
    assert_eq!(frame(&mut h), PathFrame::Machine);
}

#[test]
fn the_context_menus_switch_the_drawing() {
    let mut h = shaft();
    h.get_all_by_label("Large diameter")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::CheckBox, "Machine axes")
        .last()
        .expect("the Browser menu's")
        .click();
    h.run_steps(2);
    assert_eq!(frame(&mut h), PathFrame::Machine);
    let rect = h.get_by_label("3-D viewport").rect();
    right_click(&mut h, rect.center());
    h.get_all_by_role_and_label(Role::CheckBox, "Machine axes")
        .last()
        .expect("the viewport menu's")
        .click();
    h.run_steps(2);
    assert_eq!(frame(&mut h), PathFrame::Part);
}

#[test]
fn three_axis_setups_have_no_toggle() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.get_by_label("Pocket floor raster").click();
    h.run_steps(2);
    stage(&mut h, "TOOLPATHS");
    assert!(
        h.query_by_role_and_label(Role::Button, "Machine axes")
            .is_none()
    );
    assert!(
        h.query_by_role_and_label(Role::CheckBox, "Machine axes")
            .is_none()
    );
}
