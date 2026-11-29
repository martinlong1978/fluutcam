// SPDX-License-Identifier: MIT OR Apache-2.0

//! The view cube in the window (issue #20): a click on a face, an edge or
//! a corner turns the camera to look from it, a drag orbits, Home goes back,
//! and none of it changes the selection.

use super::*;
use crate::viewport::Camera;
use crate::viewport::cube::{CubeView, Region, face_point};
use egui::accesskit::Role;
use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, TAU};

/// The screen point of cube point `p` as the window draws the cube now.
fn on_cube(h: &Harness<'static, State>, p: glam::Vec3) -> egui::Pos2 {
    let r = h.get_by_label("View cube").rect();
    let cam = h.state().as_ref().expect("built").view.camera;
    let centre = glam::Vec2::new(r.center().x, r.center().y);
    let q = CubeView::new(&cam, centre, crate::ui::view_cube::SIDE).to_screen(p);
    egui::pos2(q.x, q.y)
}

/// A press and a release at `at`, then time for the turn to end.
fn click_at(h: &mut Harness<'static, State>, at: egui::Pos2) {
    h.hover_at(at);
    h.drag_at(at);
    h.drop_at(at);
    h.run_steps(4);
}

fn camera(h: &mut Harness<'static, State>) -> Camera {
    app(h).view.camera
}

/// `a` and `b` are the same angle, give or take whole turns.
fn same_angle(a: f32, b: f32) -> bool {
    ((a - b) / TAU - ((a - b) / TAU).round()).abs() < 1e-4
}

#[test]
fn clicking_the_cube_turns_the_view_and_does_not_pick() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    let selected = app(&mut h).ui.selection.clone();
    let start = camera(&mut h);
    // The face Front: the view looks from -Y toward +Y.
    let at = on_cube(&h, Region::FRONT.dir());
    click_at(&mut h, at);
    let c = camera(&mut h);
    assert!(same_angle(c.yaw, -FRAC_PI_2), "{c:?}");
    assert!(c.pitch.abs() < 1e-5, "{c:?}");
    assert_eq!((c.target, c.distance), (start.target, start.distance));
    // The rim of Front by Top: the edge, 45 degrees between them.
    let at = on_cube(&h, face_point(Region::FRONT, 0.85, 0.0));
    click_at(&mut h, at);
    let c = camera(&mut h);
    assert!(same_angle(c.yaw, -FRAC_PI_2), "{c:?}");
    assert!((c.pitch - FRAC_PI_4).abs() < 1e-5, "{c:?}");
    // Top, now in sight: straight down.
    let at = on_cube(&h, Region::TOP.dir());
    click_at(&mut h, at);
    assert!((camera(&mut h).pitch - FRAC_PI_2).abs() < 1e-5);
    // A corner of Top: the isometric view from Top, Back and Left.
    let at = on_cube(&h, face_point(Region::TOP, -0.85, 0.85));
    click_at(&mut h, at);
    let [_, _, back] = camera(&mut h).axes();
    assert!((back - Region([-1, 1, 1]).dir()).length() < 1e-4, "{back}");
    // None of these clicks picked or selected anything.
    assert_eq!(app(&mut h).ui.selection, selected);
    // Home: the view the viewport fits with.
    h.get_by_role_and_label(Role::Button, "Home view").click();
    h.run_steps(4);
    let c = camera(&mut h);
    let home = Camera::fit(None);
    assert!(same_angle(c.yaw, home.yaw), "{c:?}");
    assert_eq!(Camera { yaw: home.yaw, ..c }, home);
}

#[test]
fn dragging_the_cube_orbits() {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    let selected = app(&mut h).ui.selection.clone();
    let before = camera(&mut h);
    let at = on_cube(&h, Region::FRONT.dir());
    h.hover_at(at);
    h.drag_at(at);
    for k in 1..=5 {
        h.hover_at(at + egui::vec2(8.0 * k as f32, 0.0));
    }
    h.drop_at(at + egui::vec2(40.0, 0.0));
    h.run_steps(4);
    let after = camera(&mut h);
    assert!(after.yaw < before.yaw - 0.1, "{before:?} {after:?}");
    assert_eq!(after.target, before.target);
    assert_eq!(app(&mut h).ui.selection, selected);
}

/// With the GPU viewport on: a click on the cube over the empty background
/// does not reach the viewport's picking, which would select the Setup.
/// Skips when the machine has no `wgpu` adapter.
#[test]
fn a_click_on_the_cube_does_not_pick_in_the_drawn_viewport() {
    use egui_kittest::wgpu::{WgpuTestRenderer, create_render_state, default_wgpu_setup};
    if crate::viewport::render::headless().is_none() {
        eprintln!("no wgpu adapter: skipped");
        return;
    }
    let render = create_render_state(
        default_wgpu_setup(),
        eframe::egui_wgpu::RendererOptions::PREDICTABLE,
    );
    let shared = render.clone();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1440.0, 900.0))
        .renderer(WgpuTestRenderer::from_render_state(render))
        .build_ui_state(
            move |ui, app: &mut State| {
                app.get_or_insert_with(|| {
                    FluutApp::new(ui.ctx(), Some(shared.clone()), None, Instant::now())
                })
                .frame(ui);
            },
            None,
        );
    h.step();
    open(&mut h, project("block"));
    stage(&mut h, "TOOLPATHS");
    h.get_by_label("Pocket floor raster").click();
    h.run_steps(2);
    let picked = Selection::Toolpath("t2".into());
    assert_eq!(app(&mut h).ui.selection, picked);
    // The view the Setup was fitted with; then the cube's Right face.
    let fitted = camera(&mut h);
    let at = on_cube(&h, Region::RIGHT.dir());
    click_at(&mut h, at);
    let c = camera(&mut h);
    assert!(same_angle(c.yaw, 0.0) && c.pitch.abs() < 1e-5, "{c:?}");
    assert_eq!(app(&mut h).ui.selection, picked);
    // Home goes back to the fitted view.
    h.get_by_role_and_label(Role::Button, "Home view").click();
    h.run_steps(4);
    let c = camera(&mut h);
    assert!(same_angle(c.yaw, fitted.yaw), "{c:?}");
    assert_eq!(
        Camera {
            yaw: fitted.yaw,
            ..c
        },
        fitted
    );
    assert_eq!(app(&mut h).ui.selection, picked);
}

/// Opens the block and returns the harness with its view settled.
fn opened_block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    h
}

#[test]
fn the_roll_arrows_turn_the_view_a_quarter_each_way_and_four_come_round() {
    let mut h = opened_block();
    let start = camera(&mut h);
    h.get_by_role_and_label(Role::Button, "Roll 90° clockwise")
        .click();
    h.run_steps(8);
    let c = camera(&mut h);
    assert!(same_angle(c.roll, -FRAC_PI_2), "{c:?}");
    // Only the roll changed: the model stays where it is on the screen.
    assert_eq!(
        (c.target, c.distance, c.yaw, c.pitch),
        (start.target, start.distance, start.yaw, start.pitch)
    );
    h.get_by_role_and_label(Role::Button, "Roll 90° anticlockwise")
        .click();
    h.run_steps(8);
    assert!(camera(&mut h).roll.abs() < 1e-4);
    for _ in 0..4 {
        h.get_by_role_and_label(Role::Button, "Roll 90° anticlockwise")
            .click();
        h.run_steps(8);
    }
    assert!(camera(&mut h).roll.abs() < 1e-4, "{:?}", camera(&mut h));
}

#[test]
fn the_ribbon_rolls_the_view_through_the_same_command() {
    let mut h = opened_block();
    h.get_by_role_and_label(Role::Button, "Roll anticlockwise")
        .click();
    h.run_steps(8);
    assert!(same_angle(camera(&mut h).roll, FRAC_PI_2));
    h.get_by_role_and_label(Role::Button, "Roll clockwise")
        .click();
    h.run_steps(8);
    assert!(camera(&mut h).roll.abs() < 1e-4);
}

#[test]
fn a_face_click_keeps_the_roll_and_home_clears_it() {
    let mut h = opened_block();
    h.get_by_role_and_label(Role::Button, "Roll 90° clockwise")
        .click();
    h.run_steps(8);
    let at = on_cube(&h, Region::FRONT.dir());
    click_at(&mut h, at);
    let c = camera(&mut h);
    assert!(same_angle(c.roll, -FRAC_PI_2), "{c:?}");
    assert!(
        same_angle(c.yaw, -FRAC_PI_2) && c.pitch.abs() < 1e-5,
        "{c:?}"
    );
    h.get_by_role_and_label(Role::Button, "Home view").click();
    h.run_steps(8);
    assert!(camera(&mut h).roll.abs() < 1e-4);
}

#[test]
fn the_viewport_context_menu_has_the_roll_commands() {
    let mut h = opened_block();
    let rect = h.get_by_label("3-D viewport").rect();
    let at = rect.left_top() + egui::vec2(rect.width() * 0.3, rect.height() * 0.6);
    h.hover_at(at);
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    h.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Secondary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(3);
    // The ribbon has the same button; the menu's is the one drawn last.
    let items = h.get_all_by_role_and_label(Role::Button, "Roll clockwise");
    assert_eq!(items.count(), 2);
    h.get_all_by_role_and_label(Role::Button, "Roll clockwise")
        .last()
        .expect("the menu item")
        .click();
    h.run_steps(8);
    assert!(same_angle(camera(&mut h).roll, -FRAC_PI_2));
}
