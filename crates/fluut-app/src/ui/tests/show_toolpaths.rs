// SPDX-License-Identifier: MIT OR Apache-2.0

//! Showing and hiding the drawn toolpaths (#247): the switch **Show
//! toolpaths** and the eye of each toolpath. Both change the view only.

use super::editing::{click_menu, gpu_harness};
use super::inspector_menu::open_more;
use super::leave_simulate::{left_simulate, viewport_menu};
use super::*;
use crate::vm::ribbon::Command;
use egui::accesskit::Role;

type H = Harness<'static, State>;

/// The toolpaths of the block, by id and name.
const BLOCK: [(&str, &str); 3] = [
    ("t1", "Pocket"),
    ("t2", "Pocket floor raster"),
    ("t3", "Cut out"),
];
const ALL: [&str; 3] = ["t1", "t2", "t3"];
const STAGES: [&str; 6] = ["MODEL", "SETUP", "TOOLPATHS", "SIMULATE", "POST", "LIBRARY"];

fn drawn(h: &mut H) -> Vec<String> {
    h.run_steps(3);
    app(h).view.paths.clone()
}

fn switched_off(h: &mut H) -> bool {
    app(h).ui.display.paths_off
}

/// Room for every group of the ribbon, which scrolls sideways when narrow.
fn widen(h: &mut H) {
    h.set_size(egui::vec2(2600.0, 900.0));
    h.run_steps(3);
}

fn select(h: &mut H, id: &str) {
    app(h).ui.selection = Selection::Toolpath(id.into());
    h.run_steps(3);
}

/// Whether the Browser's eye of `name` is open.
fn eye_open(h: &H, name: &str) -> bool {
    let label = format!("Show toolpath {name}");
    let n = h.get_by_role_and_label(Role::CheckBox, &label);
    n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

fn click_eye(h: &mut H, name: &str) {
    h.get_by_role_and_label(Role::CheckBox, &format!("Show toolpath {name}"))
        .click();
    h.run_steps(3);
}

fn ribbon(h: &mut H, label: &str) {
    h.get_all_by_role_and_label(Role::Button, label)
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
}

fn menu_switch(h: &mut H) {
    viewport_menu(h);
    h.get_all_by_role_and_label(Role::CheckBox, "Show toolpaths")
        .last()
        .expect("the viewport menu's")
        .click();
    h.run_steps(3);
}

fn search(h: &mut H, words: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text(words.into()));
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
}

#[test]
fn show_toolpaths_is_one_command_in_every_place() {
    let mut h = left_simulate();
    stage(&mut h, "SIMULATE");
    assert_eq!(drawn(&mut h), ALL);
    let sim = app(&mut h).view.sim;
    assert!(sim.stock && sim.tool.is_some());
    let revision = snapshot(&mut h).revision;
    // The ribbon. The stock and the tool stay.
    ribbon(&mut h, "Show toolpaths");
    assert!(switched_off(&mut h));
    assert!(drawn(&mut h).is_empty());
    assert_eq!(app(&mut h).view.sim, sim);
    assert!(!eye_open(&h, "Cut out"));
    // The viewport's menu.
    menu_switch(&mut h);
    assert_eq!(drawn(&mut h), ALL);
    // The command search.
    search(&mut h, "show toolpaths");
    assert!(drawn(&mut h).is_empty());
    // A key of the user's.
    let chord = crate::vm::shortcuts::Chord::plain("F9");
    let keys = &mut app(&mut h).ui.keys;
    keys.set(Command::ShowToolpaths, Some(chord)).unwrap();
    h.key_press(egui::Key::F9);
    assert_eq!(drawn(&mut h), ALL);
    // A view state: nothing changed in the project.
    let s = snapshot(&mut h);
    assert_eq!(s.revision, revision);
    assert!(s.stale_paths.is_empty() && !s.can_undo);
}

#[test]
fn the_switch_stays_as_set_on_every_tab() {
    let mut h = left_simulate();
    assert_eq!(drawn(&mut h), ALL);
    menu_switch(&mut h);
    for tab in STAGES {
        stage(&mut h, tab);
        assert!(drawn(&mut h).is_empty(), "{tab}");
        assert!(switched_off(&mut h), "{tab}");
    }
    // The viewport's menu of another tab switches them on and stays there.
    stage(&mut h, "MODEL");
    menu_switch(&mut h);
    assert_eq!(app(&mut h).ui.stage, crate::vm::ribbon::Stage::Model);
    assert_eq!(drawn(&mut h), ALL);
}

#[test]
fn the_eye_of_a_toolpath_hides_that_one() {
    let mut h = left_simulate();
    let revision = snapshot(&mut h).revision;
    assert!(eye_open(&h, "Cut out"));
    click_eye(&mut h, "Cut out");
    assert_eq!(drawn(&mut h), ["t1", "t2"]);
    assert!(!eye_open(&h, "Cut out"));
    assert!(!switched_off(&mut h));
    for tab in STAGES {
        stage(&mut h, tab);
        assert_eq!(drawn(&mut h), ["t1", "t2"], "{tab}");
    }
    stage(&mut h, "TOOLPATHS");
    click_eye(&mut h, "Cut out");
    assert_eq!(drawn(&mut h), ALL);
    let s = snapshot(&mut h);
    assert_eq!(s.revision, revision);
    assert!(s.stale_paths.is_empty() && !s.can_undo);
}

#[test]
fn hide_isolate_and_show_all_are_in_every_place_of_a_toolpath() {
    let mut h = left_simulate();
    widen(&mut h);
    for (id, _) in BLOCK {
        for tab in ["MODEL", "TOOLPATHS", "SIMULATE"] {
            stage(&mut h, tab);
            select(&mut h, id);
            ribbon(&mut h, "Hide toolpath");
            assert!(!drawn(&mut h).contains(&id.to_owned()), "{tab} {id}");
            ribbon(&mut h, "Show toolpath");
            assert_eq!(drawn(&mut h), ALL, "{tab} {id}");
        }
    }
    stage(&mut h, "TOOLPATHS");
    select(&mut h, "t2");
    ribbon(&mut h, "Isolate");
    assert_eq!(drawn(&mut h), ["t2"]);
    ribbon(&mut h, "Show all");
    assert_eq!(drawn(&mut h), ALL);
    // The inspector's menu.
    open_more(&mut h);
    click_menu(&mut h, "Hide toolpath");
    assert_eq!(drawn(&mut h), ["t1", "t3"]);
    assert!(
        h.query_by_label_contains("Hidden in the viewport")
            .is_some()
    );
    open_more(&mut h);
    click_menu(&mut h, "Show all");
    assert_eq!(drawn(&mut h), ALL);
    // The row's context menu.
    h.get_all_by_label("Cut out")
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    click_menu(&mut h, "Isolate");
    assert_eq!(drawn(&mut h), ["t3"]);
    // The command search.
    search(&mut h, "hide toolpath");
    assert!(drawn(&mut h).is_empty());
    search(&mut h, "show all");
    assert_eq!(drawn(&mut h), ALL);
}

/// With all switched off every eye is struck through. A click on one shows
/// that toolpath, and nothing else changes on the screen.
#[test]
fn an_eye_clicked_while_all_are_off_shows_that_toolpath_only() {
    let mut h = left_simulate();
    widen(&mut h);
    menu_switch(&mut h);
    assert!(drawn(&mut h).is_empty());
    for (_, name) in BLOCK {
        assert!(!eye_open(&h, name), "{name}");
    }
    click_eye(&mut h, "Pocket floor raster");
    assert!(!switched_off(&mut h));
    assert_eq!(drawn(&mut h), ["t2"]);
    assert!(eye_open(&h, "Pocket floor raster"));
    // The switch keeps what the eyes say.
    menu_switch(&mut h);
    menu_switch(&mut h);
    assert_eq!(drawn(&mut h), ["t2"]);
    // The command of a row does the same.
    menu_switch(&mut h);
    select(&mut h, "t3");
    ribbon(&mut h, "Show toolpath");
    assert_eq!(drawn(&mut h), ["t3"]);
}

#[test]
fn hidden_toolpaths_are_calculated_simulated_and_posted() {
    let mut h = left_simulate();
    let before = snapshot(&mut h).sims["s1"].duration;
    menu_switch(&mut h);
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    let s = snapshot(&mut h);
    assert_eq!(s.sims["s1"].duration, before);
    assert_eq!(s.paths.len(), 3);
    assert_eq!(s.runs("s1").len(), 3);
}

#[test]
fn a_finding_clicked_still_goes_to_its_place() {
    let zero = "zero        = { x = \"stock_left\" }";
    let clamp = format!(
        "{zero}\nfixtures = [{{ kind = \"clamp\", min = [26, 3, 0], max = [27, 4, 8.7] }}]"
    );
    let mut h = super::findings::simulated("flipside", "hidden_finding", &[(zero, &clamp)]);
    app(&mut h).ui.display.paths_off = true;
    assert!(drawn(&mut h).is_empty());
    h.get_by_label_contains("the tool meets the clamp").click();
    h.run_steps(3);
    let a = app(&mut h);
    assert!(a.ui.focus.is_some());
    assert_eq!(a.view.sim.finding, a.ui.focus);
    assert!(a.ui.display.paths_off);
}

#[test]
fn a_hidden_toolpath_cannot_be_picked_in_the_viewport() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: a_hidden_toolpath_cannot_be_picked skipped");
        return;
    };
    h.step();
    open(&mut h, project("block"));
    stage(&mut h, "TOOLPATHS");
    app(&mut h).jobs.simulate("s1");
    settle(&mut h);
    let cut = Selection::Toolpath("t3".into());
    let rect = h.get_by_label("3-D viewport").rect();
    let points = snapshot(&mut h).drawn("t3").unwrap().0.lines.points.clone();
    let camera = app(&mut h).view.camera;
    let size = glam::Vec2::new(rect.width(), rect.height());
    let click = |h: &mut H, at: egui::Pos2| {
        app(h).ui.selection = Selection::Setup("s1".into());
        h.hover_at(at);
        for pressed in [true, false] {
            h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            h.run_steps(1);
        }
        h.run_steps(2);
        app(h).ui.selection.clone()
    };
    // A place on the screen that picks the toolpath, clear of the controls
    // at the edges of the view.
    let inner = rect.shrink(120.0);
    let at = points
        .iter()
        .filter_map(|p| camera.project(glam::Vec3::from(*p), size))
        .map(|q| rect.min + egui::vec2(q.x, q.y))
        .filter(|q| inner.contains(*q))
        .take(40)
        .find(|q| click(&mut h, *q) == cut)
        .expect("a place where a click takes the toolpath");
    app(&mut h).ui.display.hidden_paths.insert("t3".into());
    h.run_steps(3);
    assert_ne!(click(&mut h, at), cut);
    app(&mut h).ui.display.hidden_paths.clear();
    h.run_steps(3);
    assert_eq!(click(&mut h, at), cut);
    app(&mut h).ui.display.paths_off = true;
    h.run_steps(3);
    assert_ne!(click(&mut h, at), cut);
}

#[test]
fn a_toolpath_that_is_gone_is_not_hidden_any_more() {
    let mut h = left_simulate();
    widen(&mut h);
    click_eye(&mut h, "Cut out");
    select(&mut h, "t3");
    let r = snapshot(&mut h).revision;
    ribbon(&mut h, "Delete");
    super::editing::newer(&mut h, r);
    assert!(app(&mut h).ui.display.hidden_paths.is_empty());
}

#[test]
fn the_switch_waits_for_a_project() {
    let mut h = harness();
    h.step();
    stage(&mut h, "SIMULATE");
    let b = h.get_by_role_and_label(Role::Button, "Show toolpaths");
    assert!(b.accesskit_node().is_disabled());
}
