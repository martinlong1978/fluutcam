// SPDX-License-Identifier: MIT OR Apache-2.0

//! The tools that draw, in the window (#139).

use super::artwork::{change, click_at, pause, sheet_with, whole};
use super::view2d::{at, button_at};
use super::*;
use crate::vm::artwork::draw::Tool;
use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, PointerButton, Pos2};
use fluut_model::project::ArtworkKind;

const NONE: Modifiers = Modifiers::NONE;

/// The sample Sheet with a tool chosen by its key, where nothing is caught.
fn drawing(name: &str, key: Key, tool: Tool) -> Harness<'static, State> {
    let mut h = sheet_with(name, &[]);
    app(&mut h).ui.view2d.snap = false;
    h.run_steps(3);
    h.key_press(key);
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.view2d.draw, Some(tool));
    h
}

/// The place `p` mm from the front left corner of the sheet, on the screen.
fn on_sheet(h: &mut Harness<'static, State>, p: [f32; 2]) -> Pos2 {
    let b = snapshot(h).scenes["s1"].plane.sheet.unwrap();
    at(h, [b[0] as f32 + p[0], b[1] as f32 + p[1]])
}

fn click(h: &mut Harness<'static, State>, p: [f32; 2]) {
    let q = on_sheet(h, p);
    click_at(h, q, false);
    pause(h);
}

/// The kind of the artwork that is selected.
fn selected(h: &mut Harness<'static, State>) -> ArtworkKind {
    h.run_steps(2);
    let s = snapshot(h);
    assert_eq!(app(h).ui.selection, whole(&["a4"]));
    s.project.artwork("a4").unwrap().kind.clone()
}

#[test]
fn a_drag_draws_a_shape_and_changes_nothing_before_its_end() {
    let mut h = drawing("shapes-drag", Key::R, Tool::Rectangle);
    let r = snapshot(&mut h).revision;
    let (from, to) = (
        on_sheet(&mut h, [20.0, 20.0]),
        on_sheet(&mut h, [80.0, 50.0]),
    );
    h.hover_at(from);
    h.step();
    button_at(&mut h, from, PointerButton::Primary, true, NONE);
    for k in 1..=4 {
        h.event(Event::PointerMoved(from + (to - from) * (k as f32 / 4.0)));
        h.step();
    }
    assert_eq!(snapshot(&mut h).revision, r);
    change(&mut h, "the drag", |h| {
        button_at(h, to, PointerButton::Primary, false, NONE);
    });
    let ArtworkKind::Rectangle { size, .. } = selected(&mut h) else {
        panic!("not a rectangle");
    };
    // Within a point of the screen.
    assert!((size[0].v - 60.0).abs() < 2.0, "{size:?}");
    assert!((size[1].v - 30.0).abs() < 2.0, "{size:?}");
    // The tool stays on, and Esc ends it.
    assert_eq!(app(&mut h).ui.view2d.draw, Some(Tool::Rectangle));
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.view2d.draw, None);
    assert_eq!(app(&mut h).ui.selection, whole(&["a4"]));
}

#[test]
fn a_click_asks_for_the_sizes() {
    let mut h = drawing("shapes-typed", Key::C, Tool::Circle);
    let r = snapshot(&mut h).revision;
    click(&mut h, [50.0, 40.0]);
    h.get_by_label("Draw: Circle");
    assert_eq!(snapshot(&mut h).revision, r);
    // Esc gives the sizes up, and the tool stays.
    h.key_press(Key::Escape);
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.view2d.draw, Some(Tool::Circle));
    click(&mut h, [50.0, 40.0]);
    change(&mut h, "Create", |h| {
        h.get_by_role_and_label(Role::Button, "Create").click();
        h.run_steps(2);
    });
    assert!(matches!(selected(&mut h), ArtworkKind::Circle { diameter } if diameter.v == 50.0));
}

#[test]
fn a_click_for_each_point_draws_a_path() {
    let mut h = drawing("shapes-path", Key::L, Tool::Line);
    let r = snapshot(&mut h).revision;
    for p in [[60.0, 20.0], [100.0, 20.0], [100.0, 40.0]] {
        click(&mut h, p);
    }
    assert_eq!(snapshot(&mut h).revision, r);
    change(&mut h, "Enter", |h| {
        h.key_press(Key::Enter);
        h.run_steps(2);
    });
    let ArtworkKind::Curves { curves, .. } = selected(&mut h) else {
        panic!("not curves");
    };
    assert_eq!(curves[0].path.matches('L').count(), 2, "{}", curves[0].path);
    assert!(!curves[0].path.ends_with('Z'));
}

#[test]
fn a_setting_of_a_shape_is_typed_in_the_inspector() {
    let mut h = drawing("shapes-settings", Key::C, Tool::Circle);
    click(&mut h, [50.0, 40.0]);
    change(&mut h, "Create", |h| {
        h.get_by_role_and_label(Role::Button, "Create").click();
        h.run_steps(2);
    });
    h.key_press(Key::Escape);
    h.run_steps(3);
    change(&mut h, "the diameter", |h| {
        super::editing::enter(h, "Diameter", "20*2");
    });
    assert!(matches!(selected(&mut h), ArtworkKind::Circle { diameter } if diameter.v == 40.0));
}

#[test]
fn enter_after_a_typed_size_creates_the_shape() {
    let mut h = drawing("shapes-enter", Key::C, Tool::Circle);
    click(&mut h, [50.0, 40.0]);
    // The first field has the keys already, with the old number.
    h.key_press_modifiers(Modifiers::COMMAND, Key::A);
    h.event(Event::Text("2*15".into()));
    h.run_steps(2);
    change(&mut h, "Enter", |h| {
        h.key_press(Key::Enter);
        h.run_steps(3);
    });
    assert!(matches!(selected(&mut h), ArtworkKind::Circle { diameter } if diameter.v == 30.0));
}
