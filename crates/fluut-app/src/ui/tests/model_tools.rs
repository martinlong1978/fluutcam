// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Model tab's tools (#61): showing and hiding bodies from the Browser,
//! its context menu, the inspector and the ribbon; Measure and Section
//! view. All three are view states: none edits the project.

use super::*;
use crate::scene::FaceGeom;
use crate::vm::measure::MeasurePick;
use egui::accesskit::Role;

const BODY: &str = "b-494";

fn block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h
}

fn hidden(h: &mut Harness<'static, State>) -> bool {
    app(h).ui.display.hidden.contains(BODY)
}

/// The project as it was opened: no edit, nothing to undo.
fn untouched(h: &mut Harness<'static, State>) {
    let s = snapshot(h);
    assert!(!s.dirty && !s.can_undo, "the project was edited");
}

/// The enabled widget among those with `label` (the ribbon's Cancel is
/// greyed out while no job runs).
fn click_enabled(h: &mut Harness<'static, State>, role: Role, label: &str) {
    h.get_all_by_role_and_label(role, label)
        .find(|n| !n.accesskit_node().is_disabled())
        .unwrap_or_else(|| panic!("no enabled {label}"))
        .click();
    h.run_steps(2);
}

#[test]
fn the_eye_in_the_browser_hides_and_shows_a_body() {
    let mut h = block();
    assert!(!hidden(&mut h));
    h.get_by_role_and_label(Role::CheckBox, "Show pocket_block")
        .click();
    h.run_steps(2);
    assert!(hidden(&mut h));
    h.get_by_role_and_label(Role::CheckBox, "Show pocket_block")
        .click();
    h.run_steps(2);
    assert!(!hidden(&mut h));
    untouched(&mut h);
}

#[test]
fn a_body_has_a_menu_and_an_inspector_with_the_ribbon_commands() {
    let mut h = block();
    // Right click selects the body and opens its menu.
    h.get_by_role_and_label(Role::Button, "pocket_block")
        .click_secondary();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, Selection::Body(BODY.into()));
    h.get_all_by_label("Hide body").last().unwrap().click();
    h.run_steps(3);
    assert!(hidden(&mut h));
    // The inspector says so, and its menu shows the body again.
    assert!(
        h.query_by_label_contains("Hidden in the viewport")
            .is_some()
    );
    assert!(h.query_by_label("Used by").is_some());
    super::inspector_menu::open_more(&mut h);
    let shows: Vec<_> = h.get_all_by_label("Show body").collect();
    assert!(shows.len() >= 2, "the ribbon's and the inspector's");
    super::editing::click_menu(&mut h, "Show body");
    h.run_steps(2);
    assert!(!hidden(&mut h));
    // Show all, from the ribbon.
    app(&mut h).ui.display.hidden.insert(BODY.into());
    h.run_steps(2);
    click_enabled(&mut h, Role::Button, "Show all");
    assert!(!hidden(&mut h));
    untouched(&mut h);
}

#[test]
fn measure_runs_from_the_ribbon_and_ends_with_esc_or_cancel() {
    let mut h = block();
    h.get_by_role_and_label(Role::Button, "Measure").click();
    h.run_steps(2);
    assert!(app(&mut h).ui.display.measure.is_some());
    assert!(
        h.query_by_label("Click a point, an edge or a face of the model.")
            .is_some()
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(app(&mut h).ui.display.measure.is_none());
    // On again, from the viewport's menu this time.
    let rect = h.get_by_label("3-D viewport").rect();
    h.hover_at(rect.center());
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: rect.center(),
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    h.run_steps(3);
    h.get_all_by_role_and_label(Role::CheckBox, "Measure")
        .last()
        .expect("the viewport menu's")
        .click();
    h.run_steps(2);
    assert!(app(&mut h).ui.display.measure.is_some());
    // The block's top and bottom: their distance, with a value to copy.
    let s = snapshot(&mut h);
    let scene = &s.scenes["s1"];
    let flat = |z: f64| {
        scene
            .face_geom
            .iter()
            .position(|g| matches!(g, FaceGeom::Plane { normal, .. } if normal[2] == z))
            .unwrap() as u32
    };
    let m = app(&mut h).ui.display.measure.as_mut().unwrap();
    m.picks = vec![MeasurePick::Face(flat(1.0)), MeasurePick::Face(flat(-1.0))];
    h.run_steps(2);
    assert!(h.query_by_label("Distance along the normal").is_some());
    h.get_all_by_role_and_label(Role::Button, "Copy")
        .next()
        .unwrap()
        .click();
    h.step();
    let copied = h.output().platform_output.commands.iter().any(|c| {
        matches!(c, egui::OutputCommand::CopyText(t) if t.parse::<f64>().is_ok_and(|v| v > 0.0))
    });
    assert!(copied, "{:?}", h.output().platform_output.commands);
    h.run_steps(2);
    click_enabled(&mut h, Role::Button, "Cancel");
    assert!(app(&mut h).ui.display.measure.is_none());
    untouched(&mut h);
}

#[test]
fn a_pick_on_a_field_ends_measure() {
    let mut h = block();
    h.get_by_role_and_label(Role::Button, "Measure").click();
    h.run_steps(2);
    app(&mut h).ui.pick = Some(crate::vm::pick::PickMode::new(
        fluut_model::ToolpathTypeId::Pocket2d,
        "t1",
        "geometry.drive_faces",
    ));
    app(&mut h).ui.selection = Selection::Toolpath("t1".into());
    h.run_steps(2);
    assert!(app(&mut h).ui.display.measure.is_none());
}

#[test]
fn section_view_is_a_view_and_never_an_edit() {
    let mut h = block();
    // The body's inspector, which has no X or Flip of its own.
    app(&mut h).ui.selection = Selection::Body(BODY.into());
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "Section view")
        .click();
    h.run_steps(2);
    let s = app(&mut h).ui.display.section.clone().expect("on");
    assert_eq!(s.plane, crate::vm::section::SectionPlane::Z);
    assert!(!s.flip);
    h.get_by_role_and_label(Role::CheckBox, "Flip").click();
    h.run_steps(2);
    assert!(app(&mut h).ui.display.section.as_ref().unwrap().flip);
    h.get_by_role_and_label(Role::Button, "X").click();
    h.run_steps(2);
    assert_eq!(
        app(&mut h).ui.display.section.as_ref().unwrap().plane,
        crate::vm::section::SectionPlane::X
    );
    // Face… waits for a click on a flat face; Esc stops waiting, and leaves
    // the section on.
    h.get_by_label("Face…").click();
    h.run_steps(2);
    assert!(app(&mut h).ui.display.section.as_ref().unwrap().picking);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let s = app(&mut h).ui.display.section.clone().expect("still on");
    assert!(!s.picking);
    // Nothing was edited, and the toolpaths are as they were.
    untouched(&mut h);
    let snap = snapshot(&mut h);
    assert!(
        ["t1", "t2", "t3"]
            .iter()
            .all(|t| snap.status(t) == crate::session::ToolpathStatus::NotCalculated)
    );
    h.get_by_label("Close section").click();
    h.run_steps(2);
    assert!(app(&mut h).ui.display.section.is_none());
}
