// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork in the window (#137): its rows, its inspector and its commands.

use super::editing::{click_menu, enter, newer_from};
use super::*;
use crate::vm::artwork::select::ArtworkSel;
use crate::vm::pick::PickMode;
use egui::accesskit::Role;
use fluut_model::ToolpathTypeId;
use fluut_model::project::Placed;

/// The sample Sheet, a copy, with the artwork `ids` selected.
pub(super) fn sheet_with(name: &str, ids: &[&str]) -> Harness<'static, State> {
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

pub(super) fn whole(ids: &[&str]) -> Selection {
    ArtworkSel::several(Some("s1"), ids.iter().map(|x| (*x).to_owned()).collect()).into()
}

pub(super) fn placed(h: &mut Harness<'static, State>, id: &str) -> Placed {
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
pub(super) fn change(
    h: &mut Harness<'static, State>,
    what: &str,
    click: impl FnOnce(&mut Harness<'static, State>),
) {
    let r = snapshot(h).revision;
    click(h);
    newer_from(h, r, what);
}

/// Clicks something of the inspector, scrolled into view first.
fn press(h: &mut Harness<'static, State>, role: Role, label: &str) {
    h.get_by_role_and_label(role, label).scroll_to_me();
    h.run_steps(4);
    h.get_by_role_and_label(role, label).click();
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
    press(&mut h, Role::CheckBox, "Keep proportions");
    h.run_steps(3);
    change(&mut h, "Width", |h| enter(h, "Width", "60"));
    let p = placed(&mut h, "a1");
    assert!(p.scale[0].v > p.scale[1].v);
    enter(&mut h, "Width", "0");
    h.run_steps(3);
    h.get_by_label("Must be above 0.");
    change(&mut h, "Mirrored", |h| {
        press(h, Role::CheckBox, "Mirrored");
    });
    let p = placed(&mut h, "a1");
    assert!(p.mirror);
    assert_eq!(p.turn.v, 270.0);
    change(&mut h, "the anchor", |h| {
        press(h, Role::RadioButton, "Back right corner");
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

/// Clicks a button of the ribbon, which is above that of the inspector.
fn ribbon(h: &mut Harness<'static, State>, label: &str) {
    let all = h.get_all_by_role_and_label(Role::Button, label);
    let top = all.min_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    top.unwrap().click();
}

/// The Draw tab works on what is selected, and so do its keys.
#[test]
fn the_draw_tab_centres_turns_and_mirrors() {
    let mut h = sheet_with("art-draw", &["a1"]);
    stage(&mut h, "DRAW");
    change(&mut h, "X", |h| enter(h, "X", "12"));
    change(&mut h, "Centre", |h| ribbon(h, "Centre on sheet"));
    assert_eq!(placed(&mut h, "a1").at.map(|n| n.v), [0.0; 2]);
    change(&mut h, "Turn", |h| ribbon(h, "Turn 90°"));
    assert_eq!(placed(&mut h, "a1").turn.v, 90.0);
    change(&mut h, "M", |h| h.key_press(egui::Key::M));
    let p = placed(&mut h, "a1");
    assert_eq!((p.mirror, p.turn.v), (true, 270.0));
    // One undo for one key.
    change(&mut h, "Undo", |h| h.get_by_label("Undo").click());
    assert!(!placed(&mut h, "a1").mirror);

    // All that the Sheet shows.
    change(&mut h, "the eye", |h| h.get_by_label("Show Holes").click());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1", "a2"]));
}

/// In a text field the letter is a letter, and Ctrl+A is all of the text.
#[test]
fn the_keys_for_artwork_wait_while_the_user_types() {
    let mut h = sheet_with("art-keys", &["a1"]);
    let r = snapshot(&mut h).revision;
    let field = |h: &Harness<'static, State>| {
        h.get_by_role_and_label(Role::TextInput, "Turn")
            .is_focused()
    };
    h.get_by_role_and_label(Role::TextInput, "Turn").focus();
    h.run_steps(3);
    assert!(field(&h));
    h.key_press(egui::Key::M);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1"]));
    settle(&mut h);
    assert_eq!(snapshot(&mut h).revision, r);
    assert!(!placed(&mut h, "a1").mirror);
}

/// 60 × 40 in the unit of the file, which names inches.
const INCH_DXF: &str = "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n1\n0\nENDSEC\n\
    0\nSECTION\n2\nENTITIES\n0\nLINE\n8\n0\n10\n0\n20\n0\n11\n60\n21\n0\n\
    0\nLINE\n8\n0\n10\n60\n20\n0\n11\n60\n21\n40\n0\nENDSEC\n0\nEOF\n";

/// Asks the ribbon for `file` and waits for the window with its size.
fn ask_for(h: &mut Harness<'static, State>, command: &str, kind: DialogKind, file: PathBuf) {
    scripted(h).answer(kind, file);
    ribbon(h, command);
    wait_for(h, "the size of the drawing", |h| {
        app(h).ui.placing.is_some()
    });
    h.run_steps(3);
}

#[test]
fn a_drawing_shows_its_size_before_it_is_placed() {
    let dir = temp("place");
    std::fs::write(dir.join("plate.dxf"), INCH_DXF).unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, super::lock::copy_of("sheet", "art-place-on"));
    stage(&mut h, "DRAW");
    let r = snapshot(&mut h).revision;
    let file = || dir.join("plate.dxf");
    ask_for(&mut h, "Place artwork", DialogKind::PlaceArtwork, file());
    h.get_by_label("Place plate.dxf");
    // What the file says is chosen; it is only a suggestion.
    h.get_by_label("in: 1524 × 1016 mm (named in the file)");
    h.get_by_label("Larger than the sheet. Check the unit, or change the size after it is placed.");
    // Cancel changes nothing.
    let cancel = h.get_all_by_role_and_label(Role::Button, "Cancel").last();
    cancel.unwrap().click();
    h.run_steps(3);
    settle(&mut h);
    assert!(app(&mut h).ui.placing.is_none());
    assert_eq!(snapshot(&mut h).revision, r);

    ask_for(&mut h, "Place artwork", DialogKind::PlaceArtwork, file());
    h.get_by_role_and_label(Role::RadioButton, "mm: 60 × 40 mm")
        .click();
    h.run_steps(3);
    assert!(h.query_by_label_contains("Larger than").is_none());
    h.key_press(egui::Key::Enter);
    newer_from(&mut h, r, "the artwork");
    settle(&mut h);
    assert_eq!(app(&mut h).ui.selection, whole(&["a4"]));
    let s = snapshot(&mut h);
    let size = s.artwork["a4"].size.unwrap();
    assert!((size[0] - 60.0).abs() < 1e-6 && (size[1] - 40.0).abs() < 1e-6);
    assert_eq!(placed(&mut h, "a4").at.map(|n| n.v), [0.0; 2]);
    h.get_by_label("Placed plate on Front");
}

/// Import model takes the same step for a drawing when there is a Sheet.
#[test]
fn import_model_asks_for_the_size_of_a_drawing_too() {
    let dir = temp("art-import");
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" width="20mm" height="10mm" viewBox="0 0 20 10">
        <rect width="20" height="10" fill="none" stroke="black"/></svg>"#;
    std::fs::write(dir.join("label.svg"), svg).unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, super::lock::copy_of("sheet", "art-import-on"));
    let r = snapshot(&mut h).revision;
    let file = dir.join("label.svg");
    ask_for(&mut h, "Import model", DialogKind::Import, file);
    h.get_by_label("The file gives its own size.");
    h.get_by_label("20 × 10 mm");
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    settle(&mut h);
    assert!(app(&mut h).ui.placing.is_none());
    assert_eq!(snapshot(&mut h).revision, r);
}

/// Where the middle of the first line of curve `id` is on the screen.
pub(super) fn on_screen(h: &mut Harness<'static, State>, id: &str) -> egui::Pos2 {
    let rect = h.get_by_label("3-D viewport").rect();
    let scene = snapshot(h).scenes["s1"].clone();
    let i = scene.edge_ids.iter().position(|e| e == id).unwrap();
    let at = scene.edges.ranges[i][0] as usize;
    let [a, b] = [0, 1].map(|k| glam::Vec3::from(scene.edges.points[at + k]));
    let size = glam::Vec2::new(rect.width(), rect.height());
    let q = app(h).view.camera.project((a + b) / 2.0, size).unwrap();
    rect.min + egui::vec2(q.x, q.y)
}

/// One click, short enough for a second one to make a double click.
pub(super) fn click_at(h: &mut Harness<'static, State>, pos: egui::Pos2, shift: bool) {
    let modifiers = egui::Modifiers {
        shift,
        ..Default::default()
    };
    h.hover_at(pos);
    for pressed in [true, false] {
        h.event_modifiers(
            egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers,
            },
            modifiers,
        );
        h.step();
    }
}

/// Steps until another click is no part of a double click.
pub(super) fn pause(h: &mut Harness<'static, State>) {
    h.run_steps(30);
}

/// The rules of D19 §5.1 with a real pointer, in the 2D view and in 3D.
#[test]
fn clicks_in_the_view_select_artwork_and_curves() {
    clicks_select("art-view-2d", true);
}

#[test]
fn clicks_in_3d_select_artwork_and_curves() {
    clicks_select("art-view-3d", false);
}

fn clicks_select(name: &str, flat: bool) {
    let Some(mut h) = super::editing::gpu_harness_with(1.0 / 60.0) else {
        eprintln!("no wgpu adapter: clicks_in_the_view skipped");
        return;
    };
    h.step();
    open(&mut h, super::lock::copy_of("sheet", name));
    app(&mut h).ui.view2d.choose(flat);
    stage(&mut h, "DRAW");
    pause(&mut h);
    let scene = snapshot(&mut h).scenes["s1"].clone();
    let first = |a: &str| {
        let mut all = scene.edge_ids.iter();
        all.find(|e| e.starts_with(a)).unwrap().clone()
    };
    let (part, sign) = (first("a1/"), first("a2/"));
    let camera = app(&mut h).view.camera;
    let at = on_screen(&mut h, &sign);
    click_at(&mut h, at, false);
    assert_eq!(app(&mut h).ui.selection, whole(&["a2"]));
    // The second click of a double click goes inside; the view stays.
    click_at(&mut h, at, false);
    let curve = sign.split_once('/').unwrap().1.to_owned();
    let inside: Selection = ArtworkSel::curves(Some("s1"), "a2", [curve].into()).into();
    assert_eq!(app(&mut h).ui.selection, inside);
    assert_eq!(app(&mut h).view.camera, camera);
    pause(&mut h);
    for up in [whole(&["a2"]), Selection::Setup("s1".into())] {
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert_eq!(app(&mut h).ui.selection, up);
    }
    click_at(&mut h, at, false);
    pause(&mut h);
    let other = on_screen(&mut h, &part);
    click_at(&mut h, other, true);
    pause(&mut h);
    assert_eq!(app(&mut h).ui.selection, whole(&["a1", "a2"]));

    // The same when a toolpath waits for a pick.
    let path = "geometry.drive_curves";
    app(&mut h).ui.selection = Selection::Toolpath("t3".into());
    change(&mut h, "an empty pick", |h| {
        let e = crate::vm::pick::clear_edit("t3", path);
        app(h).jobs.edit(e);
    });
    app(&mut h).ui.pick = Some(PickMode::new(ToolpathTypeId::Contour2d, "t3", path));
    pause(&mut h);
    let picks = |h: &mut Harness<'static, State>| {
        let all = crate::vm::pick::selected(&snapshot(h), "t3", path);
        all.iter().map(|x| x.id().to_owned()).collect::<Vec<_>>()
    };
    let at = on_screen(&mut h, &sign);
    h.hover_at(at);
    h.run_steps(3);
    let hover = app(&mut h).ui.pick.as_ref().unwrap().hover.clone();
    assert_eq!(hover, Some(fluut_model::Sel::artwork("a2", None)));
    click_at(&mut h, at, false);
    settle(&mut h);
    assert_eq!(picks(&mut h), ["a2"]);
    h.get_by_label("Geometry").click();
    h.run_steps(3);
    h.get_by_label("Sign, whole artwork");
    pause(&mut h);
    click_at(&mut h, at, false);
    click_at(&mut h, at, false);
    settle(&mut h);
    assert_eq!(picks(&mut h), [sign]);
    // Esc leaves the artwork first, and the pick after that.
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert_eq!(app(&mut h).ui.pick.as_ref().unwrap().inside, None);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(app(&mut h).ui.pick.is_none());
    assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t3".into()));
}
