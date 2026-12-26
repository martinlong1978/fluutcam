// SPDX-License-Identifier: MIT OR Apache-2.0

//! The 2D view of a Sheet in the window (#138).

use super::artwork::{pause, sheet_with};
use super::*;
use crate::viewport::Camera;
use egui::accesskit::Role;
use egui::{Event, Modifiers, PointerButton, Pos2, vec2};

fn camera(h: &mut Harness<'static, State>) -> Camera {
    app(h).view.camera
}

pub(super) fn viewport(h: &Harness<'static, State>) -> egui::Rect {
    h.get_by_label("3-D viewport").rect()
}

/// Presses or releases `button` at `pos`.
pub(super) fn button_at(
    h: &mut Harness<'static, State>,
    pos: Pos2,
    button: PointerButton,
    pressed: bool,
    modifiers: Modifiers,
) {
    let e = Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers,
    };
    h.event_modifiers(e, modifiers);
    h.step();
}

/// Drags `button` from `from` by `by`, in four moves.
pub(super) fn drag(
    h: &mut Harness<'static, State>,
    button: PointerButton,
    modifiers: Modifiers,
    from: Pos2,
    by: egui::Vec2,
) {
    h.hover_at(from);
    h.step();
    button_at(h, from, button, true, modifiers);
    for k in 1..=4 {
        let at = from + by * (k as f32 / 4.0);
        h.event_modifiers(Event::PointerMoved(at), modifiers);
        h.step();
    }
    button_at(h, from + by, button, false, modifiers);
    h.step();
}

#[test]
fn a_sheet_opens_flat_and_then_the_window_keeps_the_choice() {
    let mut h = sheet_with("flat-first", &[]);
    h.run_steps(3);
    let c = camera(&mut h);
    assert!(c.flat);
    // All of the sheet is there.
    let rect = viewport(&h);
    let scene = snapshot(&mut h).scenes["s1"].clone();
    let b = scene.stock.unwrap();
    for p in [b.min, b.max] {
        let q = c.project(p.into(), glam::Vec2::new(rect.width(), rect.height()));
        let q = rect.min + vec2(q.unwrap().x, q.unwrap().y);
        assert!(rect.shrink(20.0).contains(q), "{q} in {rect}");
    }
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert!(!camera(&mut h).flat);
    app(&mut h).ui.selection = Selection::Toolpath("t3".into());
    h.run_steps(3);
    assert!(!camera(&mut h).flat, "the choice of the user stays");
    // The switch in the viewport does the same.
    h.get_by_role_and_label(Role::Button, "2D").click();
    h.run_steps(3);
    assert!(camera(&mut h).flat);
    h.get_by_role_and_label(Role::Button, "2D").click();
    h.run_steps(3);
    assert!(camera(&mut h).flat, "it is on already");
    h.get_by_role_and_label(Role::Button, "3D").click();
    h.run_steps(3);
    assert!(!camera(&mut h).flat);
}

#[test]
fn other_setups_never_show_flat() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(3);
    let c = camera(&mut h);
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert_eq!(camera(&mut h), c);
    assert!(h.query_by_role_and_label(Role::Button, "2D").is_none());
    h.get_by_label("Roll 90° clockwise");
}

#[test]
fn a_turn_with_the_mouse_leaves_the_flat_view() {
    let mut h = sheet_with("flat-turn", &[]);
    h.run_steps(3);
    let from = viewport(&h).center();
    let shift = Modifiers::SHIFT;
    let flat = camera(&mut h);
    // The middle button moves it, and with Shift it turns it.
    let by = vec2(40.0, 24.0);
    drag(&mut h, PointerButton::Middle, Modifiers::NONE, from, by);
    let moved = camera(&mut h);
    assert!(moved.flat);
    let size = viewport(&h).size();
    let at = |c: &Camera| {
        let q = c.project(glam::Vec3::ZERO, glam::Vec2::new(size.x, size.y));
        q.unwrap()
    };
    let went = at(&moved) - at(&flat);
    assert!(
        (went - glam::Vec2::new(40.0, 24.0)).length() < 0.5,
        "{went}"
    );
    drag(&mut h, PointerButton::Middle, shift, from, by);
    let turned = camera(&mut h);
    assert!(!turned.flat);
    assert_eq!(turned.target, moved.target);
    // It starts from above.
    assert!(turned.pitch > 1.3 && turned.pitch < 1.9, "{turned:?}");
    assert!(!app(&mut h).ui.view2d.flat);

    // So does a drag of the cube.
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert!(camera(&mut h).flat);
    assert!(h.query_by_label("Roll 90° clockwise").is_none());
    let cube = h.get_by_label("View cube").rect().center();
    drag(&mut h, PointerButton::Primary, Modifiers::NONE, cube, by);
    assert!(!camera(&mut h).flat);
    h.get_by_label("Roll 90° clockwise");
}

#[test]
fn the_wheel_zooms_about_the_pointer() {
    let mut h = sheet_with("flat-zoom", &[]);
    h.run_steps(3);
    let rect = viewport(&h);
    let at = rect.min + rect.size() * vec2(0.7, 0.3);
    let size = glam::Vec2::new(rect.width(), rect.height());
    let local = glam::Vec2::new(at.x - rect.min.x, at.y - rect.min.y);
    let before = camera(&mut h);
    h.hover_at(at);
    h.step();
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, 120.0),
        phase: egui::TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    h.run_steps(12);
    let after = camera(&mut h);
    assert!(after.distance < before.distance);
    let (a, b) = (before.plane(local, size), after.plane(local, size));
    let off = (a[0] - b[0]).abs() + (a[1] - b[1]).abs();
    assert!(off < 0.01, "{a:?} {b:?}");
}

/// The letters of the 2D view wait for a text field and for a pick.
#[test]
fn the_letter_does_nothing_while_something_waits() {
    let mut h = sheet_with("flat-keys", &["a1"]);
    h.run_steps(3);
    h.get_by_role_and_label(Role::TextInput, "Turn").focus();
    h.run_steps(3);
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert!(camera(&mut h).flat);
    app(&mut h).ui.selection = Selection::Toolpath("t3".into());
    pause(&mut h);
    let id = fluut_model::ToolpathTypeId::Contour2d;
    let mode = crate::vm::pick::PickMode::new(id, "t3", "geometry.drive_curves");
    app(&mut h).ui.pick = Some(mode);
    h.run_steps(3);
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert!(camera(&mut h).flat);
    assert!(app(&mut h).ui.pick.is_some());
}

/// The grid and its key belong to the 2D view.
#[test]
fn the_grid_is_a_switch_of_the_flat_view() {
    let mut h = sheet_with("flat-grid", &[]);
    h.run_steps(3);
    assert!(app(&mut h).ui.view2d.grid);
    h.key_press(egui::Key::G);
    h.run_steps(3);
    assert!(!app(&mut h).ui.view2d.grid);
    h.get_by_role_and_label(Role::CheckBox, "Grid").click();
    h.run_steps(3);
    assert!(app(&mut h).ui.view2d.grid);
    h.key_press(egui::Key::D);
    h.run_steps(3);
    assert!(h.query_by_role_and_label(Role::CheckBox, "Grid").is_none());
    h.key_press(egui::Key::G);
    h.run_steps(3);
    assert!(
        app(&mut h).ui.view2d.grid,
        "nothing to see, nothing to change"
    );
}

/// The place `p` of the frame of the sheet's scene, on the screen.
pub(super) fn at(h: &mut Harness<'static, State>, p: [f32; 2]) -> Pos2 {
    let rect = viewport(h);
    let size = glam::Vec2::new(rect.width(), rect.height());
    let q = camera(h).project(glam::Vec3::new(p[0], p[1], 0.0), size);
    let q = q.unwrap();
    rect.min + vec2(q.x, q.y)
}

/// Drags the left button from the one place to the other.
fn sweep(h: &mut Harness<'static, State>, modifiers: Modifiers, from: [f32; 2], to: [f32; 2]) {
    let (a, b) = (at(h, from), at(h, to));
    drag(h, PointerButton::Primary, modifiers, a, b - a);
}

#[test]
fn a_box_selects_artwork() {
    let mut h = sheet_with("flat-box", &[]);
    h.run_steps(3);
    let none = Modifiers::NONE;
    // To the right: only the sign is fully inside.
    sweep(&mut h, none, [-30.0, 22.0], [30.0, -22.0]);
    assert_eq!(app(&mut h).ui.selection, super::artwork::whole(&["a2"]));
    // To the left: the part touches it. With Shift it comes to the sign.
    let shift = Modifiers::SHIFT;
    sweep(&mut h, shift, [-45.0, -20.0], [-58.0, 25.0]);
    let two = super::artwork::whole(&["a1", "a2"]);
    assert_eq!(app(&mut h).ui.selection, two);
    // Esc gives a box up, and nothing else.
    let (a, b) = (at(&mut h, [-30.0, 22.0]), at(&mut h, [30.0, -22.0]));
    h.hover_at(a);
    h.step();
    button_at(&mut h, a, PointerButton::Primary, true, none);
    h.event(Event::PointerMoved(b));
    h.step();
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    button_at(&mut h, b, PointerButton::Primary, false, none);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, two);
    // In 3D the same drag turns the view.
    h.key_press(egui::Key::D);
    h.run_steps(3);
    let c = camera(&mut h);
    let from = viewport(&h).center();
    drag(&mut h, PointerButton::Primary, none, from, vec2(60.0, 20.0));
    assert_ne!(camera(&mut h).yaw, c.yaw);
    assert_eq!(app(&mut h).ui.selection, two);
}

/// A Sheet that opens after another project shows whole, although its id is the
/// same.
#[test]
fn a_sheet_shows_whole_after_another_project() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(3);
    open(&mut h, project("sheet"));
    h.run_steps(3);
    // The middle of the sheet of 120 × 80, whose zero is there.
    let whole = |h: &mut Harness<'static, State>| {
        let (a, b) = (at(h, [-60.0, 40.0]), at(h, [60.0, -40.0]));
        let rect = viewport(h);
        let middle = a + (b - a) / 2.0;
        assert!(middle.distance(rect.center()) < 1.0, "{a} {b} {rect}");
        assert!(rect.contains(a) && rect.contains(b), "{a} {b} {rect}");
        assert!((b.x - a.x) > 0.5 * rect.width().min(rect.height()));
    };
    whole(&mut h);
}
