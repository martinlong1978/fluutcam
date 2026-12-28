// SPDX-License-Identifier: MIT OR Apache-2.0

//! The inspector's one menu of commands (#227): **⋯** at the end of the line
//! with the name lists what the object's context menu in the Browser lists.

use super::artwork::sheet_with;
use super::editing::{click_menu, newer};
use super::*;
use crate::vm::inspector::InspectorVm;
use egui::accesskit::Role;
use std::collections::BTreeSet;

pub(super) const MORE: &str = "More commands";

/// Opens the menu of the inspector.
pub(super) fn open_more(h: &mut Harness<'static, State>) {
    h.get_by_role_and_label(Role::Button, MORE).click();
    h.run_steps(3);
}

/// Runs a command from the menu of the inspector.
pub(super) fn from_more(h: &mut Harness<'static, State>, label: &str) {
    open_more(h);
    click_menu(h, label);
}

/// A button or check box on screen: its name, whether it is greyed out, and
/// its place.
type Control = (String, bool, [i32; 4]);

fn controls(h: &Harness<'static, State>) -> Vec<Control> {
    let mut out = Vec::new();
    for role in [Role::Button, Role::CheckBox] {
        for n in h.query_all_by_role(role) {
            let r = n.rect();
            let place = [r.top(), r.left(), r.width(), r.height()].map(|x| x.round() as i32);
            let a = n.accesskit_node();
            let name = a.label().unwrap_or_default();
            out.push((name, a.is_disabled(), place));
        }
    }
    out
}

/// The entries of the menu that `open` opens, from the top: those controls
/// that were not there before.
fn menu_entries(
    h: &mut Harness<'static, State>,
    open: impl FnOnce(&mut Harness<'static, State>),
) -> Vec<(String, bool)> {
    let before: BTreeSet<Control> = controls(h).into_iter().collect();
    open(h);
    let mut new: Vec<Control> = controls(h)
        .into_iter()
        .filter(|c| !before.contains(c))
        .collect();
    new.sort_by_key(|c| c.2);
    new.into_iter().map(|c| (c.0, c.1)).collect()
}

fn close_menu(h: &mut Harness<'static, State>) {
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(!egui::Popup::is_any_open(&h.ctx));
}

/// The menu of the inspector and the menu of the Browser row `row` of the
/// selected object.
fn same_menus(h: &mut Harness<'static, State>, what: &str, row: &str) {
    h.run_steps(3);
    let inspector = menu_entries(h, open_more);
    close_menu(h);
    let browser = menu_entries(h, |h| {
        h.query_all_by_label(row)
            .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
            .unwrap_or_else(|| panic!("no row `{row}`"))
            .click_secondary();
        h.run_steps(3);
    });
    close_menu(h);
    assert!(!inspector.is_empty(), "{what}: no menu");
    assert_eq!(inspector, browser, "{what}");
}

fn block() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    stage(&mut h, "MODEL");
    h
}

fn select(h: &mut Harness<'static, State>, s: Selection) {
    app(h).ui.selection = s;
    h.run_steps(3);
}

#[test]
fn the_menu_is_the_context_menu_of_a_setup_and_a_toolpath() {
    let mut h = block();
    select(&mut h, Selection::Setup("s1".into()));
    let name = snapshot(&mut h).project.setups[0].name.clone();
    same_menus(&mut h, "Setup", &name);
    select(&mut h, Selection::Toolpath("t2".into()));
    let name = snapshot(&mut h)
        .project
        .toolpath("t2")
        .unwrap()
        .1
        .name
        .clone();
    same_menus(&mut h, "toolpath", &name);
}

#[test]
fn the_menu_is_the_context_menu_of_the_model_a_body_and_a_library() {
    let mut h = block();
    select(&mut h, Selection::Model);
    same_menus(&mut h, "model", "Model");
    let r = snapshot(&mut h).revision;
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(
        fluut_model::edit::Edit::SetToolLibraries(vec!["shop.tools.toml".into()]),
    ));
    newer(&mut h, r);
    select(&mut h, Selection::ToolLibrary(0));
    same_menus(&mut h, "tool library", "shop.tools.toml");
    let (id, label) = {
        let s = snapshot(&mut h);
        let body = &s.project.geometry[0].bodies[0];
        let id = body.id.clone();
        let item = Selection::Body(id.clone());
        let InspectorVm::Body(vm) = InspectorVm::new(Some(&s), &item, "") else {
            panic!("a body");
        };
        let label = vm.title;
        (id, label)
    };
    select(&mut h, Selection::Body(id));
    // Under Model: the row may need the Model to be open.
    same_menus(&mut h, "body", &label);
}

#[test]
fn the_menu_is_the_context_menu_of_artwork() {
    let mut h = sheet_with("menu-art", &["a1"]);
    same_menus(&mut h, "artwork", "Part");
    select(&mut h, super::artwork::whole(&["a1", "a2"]));
    same_menus(&mut h, "several artworks", "Part");
}

/// No command stays under the name: the settings start there.
#[test]
fn the_settings_start_under_the_name() {
    let mut h = block();
    select(&mut h, Selection::Toolpath("t2".into()));
    let more = h.get_by_role_and_label(Role::Button, MORE).rect();
    let tool = h.get_by_role_and_label(Role::Button, "Tool").rect();
    // The name, the line under it and the separator.
    assert!(tool.top() - more.bottom() < 60.0, "{more:?} {tool:?}");
    for label in ["Calculate selected", "Duplicate", "Delete", "Simulate"] {
        let inside = h
            .query_all_by_role_and_label(Role::Button, label)
            .any(|n| n.rect().left() > tool.left() - 8.0 && n.rect().top() > more.top());
        assert!(!inside, "{label} is still a button of the inspector");
    }
}

#[test]
fn the_button_stays_when_the_name_is_long() {
    let mut h = block();
    select(&mut h, Selection::Toolpath("t2".into()));
    let before = h.get_by_role_and_label(Role::Button, MORE).rect();
    let r = snapshot(&mut h).revision;
    let long = "A very long name of a toolpath that never ends, ".repeat(4);
    let item = Selection::Toolpath("t2".into());
    let edit = crate::vm::tree::rename_edit(&item, &long).unwrap();
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(edit));
    newer(&mut h, r);
    h.run_steps(3);
    assert_eq!(h.get_by_role_and_label(Role::Button, MORE).rect(), before);
}

/// Add tool stays in sight under the picker, also with one tool.
#[test]
fn add_tool_stays_under_the_picker_of_the_tool() {
    let mut h = block();
    select(&mut h, Selection::Toolpath("t2".into()));
    h.get_by_role_and_label(Role::Button, "Tool").click();
    h.run_steps(3);
    let add = h.get_by_role_and_label(Role::Button, "Add tool").rect();
    let more = h.get_by_role_and_label(Role::Button, MORE).rect();
    assert!(add.top() > more.bottom(), "{add:?}");
    let r = snapshot(&mut h).revision;
    h.get_by_role_and_label(Role::Button, "Add tool").click();
    newer(&mut h, r);
    h.run_steps(2);
    // Once: the list has its own.
    let count = h
        .query_all_by_role_and_label(Role::Button, "Add tool")
        .count();
    assert_eq!(count, 1);
}

#[test]
fn the_button_and_the_menu_work_from_the_keyboard() {
    let mut h = block();
    select(&mut h, Selection::Toolpath("t2".into()));
    h.get_by_role_and_label(Role::Button, MORE).focus();
    h.run_steps(2);
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert!(egui::Popup::is_any_open(&h.ctx));
    let focused = |h: &Harness<'static, State>| {
        h.query_all_by_role(Role::Button)
            .find(|n| n.accesskit_node().is_focused())
            .and_then(|n| n.accesskit_node().label())
    };
    assert_eq!(focused(&h).as_deref(), Some("Calculate selected"));
    h.key_press(egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(focused(&h).as_deref(), Some("Simulate"));
    h.key_press(egui::Key::ArrowUp);
    h.run_steps(2);
    let r = snapshot(&mut h).revision;
    h.key_press(egui::Key::Enter);
    newer(&mut h, r);
    h.run_steps(2);
    assert!(!egui::Popup::is_any_open(&h.ctx));
}
