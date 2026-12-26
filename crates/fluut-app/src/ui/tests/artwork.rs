// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork in the window (#137): its rows, its inspector and its commands.

use super::editing::{click_menu, enter, newer_from};
use super::*;
use crate::vm::artwork::select::ArtworkSel;
use egui::accesskit::Role;
use fluut_model::project::Placed;

/// The sample Sheet, a copy, with the artwork `ids` selected.
fn sheet_with(name: &str, ids: &[&str]) -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, super::lock::copy_of("sheet", name));
    select(&mut h, ids);
    h
}

fn select(h: &mut Harness<'static, State>, ids: &[&str]) {
    app(h).ui.selection = whole(ids);
    h.run_steps(3);
}

fn whole(ids: &[&str]) -> Selection {
    ArtworkSel::several(Some("s1"), ids.iter().map(|x| (*x).to_owned()).collect()).into()
}

fn placed(h: &mut Harness<'static, State>, id: &str) -> Placed {
    let s = snapshot(h);
    s.project.setup("s1").unwrap().placed(id).unwrap().clone()
}

/// The row of an artwork or toolpath in the Browser: the leftmost button of
/// that name, since a toolpath may have the name of an artwork.
fn row<'a>(h: &'a Harness<'static, State>, label: &'a str) -> egui_kittest::Node<'a> {
    let all = h.query_all_by_role_and_label(Role::Button, label);
    all.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
        .unwrap()
}

/// Clicks `what` and waits for the edit it makes.
fn change(
    h: &mut Harness<'static, State>,
    what: &str,
    click: impl FnOnce(&mut Harness<'static, State>),
) {
    let r = snapshot(h).revision;
    click(h);
    newer_from(h, r, what);
}

#[test]
fn a_sheet_has_a_list_of_artwork_and_one_of_toolpaths() {
    let mut h = sheet_with("art-rows", &[]);
    let top = |l: &str| h.get_by_label(l).rect().top();
    // The heading, not the ribbon tab, which is upper case.
    assert!(top("Artwork") < top("Toolpaths"));
    for name in ["Part", "Holes"] {
        assert!(row(&h, name).rect().top() < top("Toolpaths"), "{name}");
    }
    row(&h, "Part").click();
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1"]));
    h.get_by_label("Artwork on Front");
    // Shift adds.
    row(&h, "Sign").click_modifiers(egui::Modifiers::SHIFT);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1", "a2"]));
    h.get_by_label("2 artworks");
}

#[test]
fn the_eye_hides_artwork_that_still_cuts() {
    let mut h = sheet_with("art-eye", &["a1"]);
    change(&mut h, "the eye", |h| h.get_by_label("Show Part").click());
    assert!(placed(&mut h, "a1").hidden);
    h.run_steps(2);
    h.get_by_label("still cut");
    h.get_by_label("Hidden in the view. The toolpaths that use it still cut it.");
    // The command of the inspector has the other name now.
    change(&mut h, "Show", |h| {
        // The ribbon has it too.
        let all: Vec<_> = h.get_all_by_role_and_label(Role::Button, "Show").collect();
        assert_eq!(all.len(), 2);
        all[1].click();
    });
    assert!(!placed(&mut h, "a1").hidden);
}

#[test]
fn the_place_is_typed_in_the_inspector() {
    let mut h = sheet_with("art-place", &["a1"]);
    change(&mut h, "Y", |h| enter(h, "Y", "3+1"));
    change(&mut h, "Turn", |h| enter(h, "Turn", "90"));
    let p = placed(&mut h, "a1");
    assert_eq!((p.at[1].v, p.turn.v), (4.0, 90.0));
    // The width takes the height along, until the user says no.
    change(&mut h, "Width", |h| enter(h, "Width", "50"));
    let p = placed(&mut h, "a1");
    assert_eq!(p.scale[0], p.scale[1]);
    h.get_by_role_and_label(Role::CheckBox, "Keep proportions")
        .click();
    h.run_steps(3);
    change(&mut h, "Width", |h| enter(h, "Width", "60"));
    let p = placed(&mut h, "a1");
    assert!(p.scale[0].v > p.scale[1].v);
    enter(&mut h, "Width", "0");
    h.run_steps(3);
    h.get_by_label("Must be above 0.");
    change(&mut h, "Mirrored", |h| {
        h.get_by_role_and_label(Role::CheckBox, "Mirrored")
            .scroll_to_me();
        h.run_steps(4);
        h.get_by_role_and_label(Role::CheckBox, "Mirrored").click();
    });
    let p = placed(&mut h, "a1");
    assert!(p.mirror);
    assert_eq!(p.turn.v, 270.0);
    change(&mut h, "the anchor", |h| {
        h.get_by_role_and_label(Role::RadioButton, "Back right corner")
            .click();
    });
    assert_eq!(placed(&mut h, "a1").anchor.as_str(), "back_right");
    // A user of it is one click away.
    let user = "Cut out on Front: whole artwork";
    h.get_by_label(user).scroll_to_me();
    h.run_steps(4);
    h.get_by_label(user).click();
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t3".into()));
}

#[test]
fn delete_names_the_toolpaths_that_use_it() {
    let mut h = sheet_with("art-delete", &["a1"]);
    let delete = |h: &mut Harness<'static, State>| {
        h.key_press(egui::Key::Delete);
        h.run_steps(3);
    };
    delete(&mut h);
    h.get_by_label("• Cut out on Front: whole artwork");
    assert_eq!(snapshot(&mut h).project.artwork.len(), 3, "asked first");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(h.query_by_label("Keep").is_none());
    assert_eq!(app(&mut h).ui.selection, whole(&["a1"]));
    delete(&mut h);
    change(&mut h, "Delete", |h| h.key_press(egui::Key::Enter));
    let s = snapshot(&mut h);
    assert_eq!(s.project.artwork.len(), 2);
    assert_eq!(s.status("t3"), crate::session::ToolpathStatus::Error);
    assert_eq!(app(&mut h).ui.selection, Selection::Setup("s1".into()));
    change(&mut h, "Undo", |h| h.get_by_label("Undo").click());
    let s = snapshot(&mut h);
    assert_eq!(s.project.artwork.len(), 3);
    assert_ne!(s.status("t3"), crate::session::ToolpathStatus::Error);
}

/// The menu of a row that is one of several selected is for all of them.
#[test]
fn the_menu_of_a_row_is_for_all_that_is_selected() {
    let mut h = sheet_with("art-menu", &["a1", "a2"]);
    row(&h, "Part").click_secondary();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1", "a2"]));
    change(&mut h, "Hide", |h| click_menu(h, "Hide"));
    assert!(placed(&mut h, "a1").hidden && placed(&mut h, "a2").hidden);
    assert!(!placed(&mut h, "a3").hidden);
    change(&mut h, "Undo", |h| h.get_by_label("Undo").click());
    assert!(!placed(&mut h, "a1").hidden && !placed(&mut h, "a2").hidden);
}

#[test]
fn a_row_is_renamed_and_moved() {
    let mut h = sheet_with("art-rename", &["a3"]);
    h.key_press(egui::Key::F2);
    h.run_steps(3);
    assert!(app(&mut h).ui.renaming.is_some());
    app(&mut h).ui.renaming.as_mut().unwrap().text = "Dowels".into();
    change(&mut h, "Rename", |h| h.key_press(egui::Key::Enter));
    row(&h, "Dowels");
    change(&mut h, "Move up", |h| h.get_by_label("Move up").click());
    let s = snapshot(&mut h);
    let on: Vec<_> = s.project.setups[0]
        .artwork
        .iter()
        .map(|x| &*x.artwork)
        .collect();
    assert_eq!(on, ["a1", "a3", "a2"]);
}
