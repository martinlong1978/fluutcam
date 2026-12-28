// SPDX-License-Identifier: MIT OR Apache-2.0

//! Setups based on others in the window (#26): New Setup based on with a
//! choice of kind, Base on… and Detach from parent, the same in the ribbon,
//! the Browser's context menu and the inspector's Based on row.

use super::editing::newer;
use super::inspector_menu::open_more;
use super::*;
use egui::accesskit::Role;
use fluut_model::project::SetupKind;

fn flipside() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("flipside"));
    h
}

/// Opens the context menu of the Browser row `label`.
fn row_menu(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_label(label).next().unwrap().click_secondary();
    h.run_steps(3);
}

/// Clicks the button labelled `label` in the menu that is open. A Browser
/// row can have the same text; a menu's entries fill its width, so the
/// widest button is the menu's.
fn click_last(h: &mut Harness<'static, State>, label: &str) {
    h.get_all_by_role_and_label(Role::Button, label)
        .max_by(|a, b| a.rect().width().total_cmp(&b.rect().width()))
        .unwrap_or_else(|| panic!("{label}"))
        .click();
    h.run_steps(3);
}

fn based_on(h: &mut Harness<'static, State>, id: &str) -> Option<String> {
    snapshot(h).project.setup(id).unwrap().based_on.clone()
}

#[test]
fn the_ribbon_offers_the_kinds_the_parent_allows() {
    let mut h = flipside();
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    stage(&mut h, "SETUP");
    h.get_all_by_label("New Setup based on selected")
        .next()
        .unwrap()
        .click();
    h.run_steps(3);
    h.get_by_label("Indexed Setup");
    assert!(h.query_by_label("3-axis Setup").is_none());
    h.get_by_label("Rotary Setup").click();
    h.run_steps(2);
    settle(&mut h);
    let s = snapshot(&mut h);
    assert_eq!(s.project.setups.len(), 3);
    let new = &s.project.setups[2];
    assert_eq!(new.based_on.as_deref(), Some("s1"));
    assert_eq!(new.kind, Some(SetupKind::Rotary));
    assert_eq!(app(&mut h).ui.selection, Selection::Setup(new.id.clone()));
}

#[test]
fn the_ribbon_detaches_and_bases_on_again() {
    let mut h = flipside();
    app(&mut h).ui.selection = Selection::Setup("s2".into());
    stage(&mut h, "SETUP");
    h.run_steps(2);
    let r = snapshot(&mut h).revision;
    // The ribbon's comes first; the inspector has one too (#72).
    h.get_all_by_label("Detach from parent")
        .next()
        .unwrap()
        .click();
    h.run_steps(2);
    newer(&mut h, r);
    assert_eq!(based_on(&mut h, "s2"), None);
    let r = snapshot(&mut h).revision;
    h.get_by_label("Base on…").click();
    h.run_steps(3);
    click_last(&mut h, "Top");
    newer(&mut h, r);
    assert_eq!(based_on(&mut h, "s2").as_deref(), Some("s1"));
}

#[test]
fn the_setup_context_menu_has_the_based_on_commands() {
    let mut h = flipside();
    // Top: nothing to base it on, no parent to leave.
    row_menu(&mut h, "Top");
    assert!(!enabled_last(&h, "Detach from parent"));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // Bottom: detach, then base it on Top again, from its own menu.
    row_menu(&mut h, "Bottom");
    let r = snapshot(&mut h).revision;
    click_last(&mut h, "Detach from parent");
    newer(&mut h, r);
    assert_eq!(based_on(&mut h, "s2"), None);
    row_menu(&mut h, "Bottom");
    // A submenu's label ends with its arrow.
    click_last(&mut h, "Base on… ›");
    let r = snapshot(&mut h).revision;
    click_last(&mut h, "Top");
    newer(&mut h, r);
    assert_eq!(based_on(&mut h, "s2").as_deref(), Some("s1"));
    // New Setup based on this: an indexed Setup based on Bottom.
    row_menu(&mut h, "Bottom");
    click_last(&mut h, "New Setup based on selected ›");
    click_last(&mut h, "Indexed Setup");
    settle(&mut h);
    let s = snapshot(&mut h);
    assert_eq!(s.project.setups.len(), 3);
    assert_eq!(s.project.setups[2].based_on.as_deref(), Some("s2"));
}

fn enabled_last(h: &Harness<'static, State>, label: &str) -> bool {
    !h.get_all_by_label(label)
        .last()
        .unwrap()
        .accesskit_node()
        .is_disabled()
}

#[test]
fn the_based_on_row_detaches_in_one_undo_step() {
    let mut h = flipside();
    app(&mut h).ui.selection = Selection::Setup("s2".into());
    h.run_steps(3);
    let before = snapshot(&mut h).project.clone();
    let r = snapshot(&mut h).revision;
    h.get_by_role_and_label(Role::ComboBox, "Based on").click();
    h.run_steps(2);
    click_last(&mut h, "None");
    newer(&mut h, r);
    assert_eq!(based_on(&mut h, "s2"), None);
    // The values stay: the orientation is now Bottom's own, not "From
    // Top".
    let s = snapshot(&mut h);
    assert!(s.project.setup("s2").unwrap().orientation.is_some());
    h.get_by_label("Undo").click();
    settle(&mut h);
    assert_eq!(snapshot(&mut h).project, before);
}

#[test]
fn the_inspector_makes_a_setup_based_on_this() {
    let mut h = flipside();
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(3);
    open_more(&mut h);
    h.get_by_label_contains("New Setup based on selected")
        .click();
    h.run_steps(3);
    h.get_by_label("Rotary Setup").click();
    h.run_steps(2);
    settle(&mut h);
    let s = snapshot(&mut h);
    assert_eq!(s.project.setups.len(), 3);
    assert_eq!(s.project.setups[2].based_on.as_deref(), Some("s1"));
}
