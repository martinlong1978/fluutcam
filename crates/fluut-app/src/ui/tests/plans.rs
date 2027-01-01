// SPDX-License-Identifier: MIT OR Apache-2.0

//! A toolpath with several tools in the window (#144): its rows in the
//! Browser, its clips on the timeline, its messages and its editor.

use super::editing::{choose, click_menu, enter, newer};
use super::inspector_menu::from_more;
use super::*;
use crate::session::ToolpathStatus;
use crate::session::tests::plans::{TWO, plan_file};
use egui::accesskit::Role;
use fluut_model::PValue;
use fluut_model::params::ParamMap;

const FIRST: &str = "12 mm flat end mill";
const SECOND: &str = "6 mm flat";

fn with(tools: &str) -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, plan_file(tools));
    h.run_steps(2);
    h
}

fn calculated(tools: &str) -> Harness<'static, State> {
    let mut h = with(tools);
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    h
}

/// The row in the Browser: the leftmost place with this name.
fn row<'a>(h: &'a Harness<'static, State>, name: &'a str) -> egui_kittest::Node<'a> {
    (h.get_all_by_label(name))
        .min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()))
        .unwrap()
}

fn chosen(h: &mut Harness<'static, State>) -> (Selection, Option<String>) {
    let ui = &app(h).ui;
    (ui.selection.clone(), ui.part().map(str::to_owned))
}

/// The state and the time of each tool are in its row. A click on it shows
/// the path of that tool and leads to its toolpath.
#[test]
fn the_tools_of_a_toolpath_have_rows_in_the_browser() {
    let mut h = calculated(TWO);
    let s = snapshot(&mut h);
    for (id, name) in [("t1~1", FIRST), ("t1~2", SECOND)] {
        let time = crate::vm::playback::clock(s.times[id]);
        let r = row(&h, name).rect();
        let beside = h.get_all_by_label(&time).any(|n| {
            let t = n.rect();
            t.left() > r.left() && (t.center().y - r.center().y).abs() < 4.0
        });
        assert!(beside, "{name}: {time}");
    }
    row(&h, SECOND).click();
    h.run_steps(3);
    let t1 = Selection::Toolpath("t1".into());
    assert_eq!(chosen(&mut h), (t1.clone(), Some("t1~2".into())));
    // The inspector is that of the toolpath.
    h.get_by_label_contains("pocket_2d · Top");
    // The toolpath itself: all its tools.
    row(&h, "Pocket").click();
    h.run_steps(3);
    assert_eq!(chosen(&mut h), (t1, None));
}

/// The menu of such a row is that of the toolpath, and so is what it does.
#[test]
fn the_menu_of_a_tool_acts_on_the_toolpath() {
    let mut h = with(TWO);
    row(&h, SECOND).click_secondary();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Disable");
    newer(&mut h, r);
    let s = snapshot(&mut h);
    for id in ["t1", "t1~1", "t1~2"] {
        assert_eq!(s.status(id), ToolpathStatus::Disabled);
    }
    row(&h, FIRST).click_secondary();
    h.run_steps(3);
    let r = s.revision;
    click_menu(&mut h, "Delete");
    newer(&mut h, r);
    let s = snapshot(&mut h);
    assert!(s.project.toolpath("t1").is_none() && s.parts.is_empty());
    h.run_steps(3);
    assert!(h.query_by_label(SECOND).is_none());
    assert_eq!(chosen(&mut h).1, None);
}

/// Each tool has a clip, and a click on it chooses that tool.
#[test]
fn a_clip_of_the_timeline_chooses_its_tool() {
    let mut h = calculated(TWO);
    h.get_by_label_contains("Pocket, 12 mm flat end mill on the timeline")
        .click();
    h.run_steps(3);
    let t1 = Selection::Toolpath("t1".into());
    assert_eq!(chosen(&mut h), (t1.clone(), Some("t1~1".into())));
    h.get_by_label_contains("Pocket, 6 mm flat on the timeline")
        .click();
    h.run_steps(3);
    assert_eq!(chosen(&mut h), (t1, Some("t1~2".into())));
    h.get_by_label_contains("Cut out on the timeline").click();
    h.run_steps(3);
    assert_eq!(chosen(&mut h), (Selection::Toolpath("t3".into()), None));
}

/// `block` with its pocket selected.
fn one_tool() -> Harness<'static, State> {
    let mut h = harness();
    h.step();
    open(&mut h, project("block"));
    h.run_steps(2);
    row(&h, "Pocket").click();
    h.run_steps(3);
    tool_tab(&mut h);
    h
}

/// Opens the Tool tab, where Add tool is in sight.
fn tool_tab(h: &mut Harness<'static, State>) {
    h.get_by_role_and_label(Role::Button, "Tool").click();
    h.run_steps(3);
}

/// Runs a command of the inspector's menu that edits the project.
fn menu(h: &mut Harness<'static, State>, label: &str) {
    let r = snapshot(h).revision;
    from_more(h, label);
    newer(h, r);
    h.run_steps(3);
}

/// Clicks the first button `label` that is not greyed out.
fn press(h: &mut Harness<'static, State>, label: &str) {
    fn found<'a>(h: &'a Harness<'static, State>, label: &'a str) -> egui_kittest::Node<'a> {
        (h.get_all_by_role_and_label(Role::Button, label))
            .find(|n| !n.accesskit_node().is_disabled())
            .unwrap_or_else(|| panic!("no button {label}"))
    }
    let r = snapshot(h).revision;
    // Add tool is under the list, which may be longer than the inspector.
    found(h, label).scroll_to_me();
    h.run_steps(5);
    found(h, label).click();
    newer(h, r);
    h.run_steps(3);
}

fn list(h: &mut Harness<'static, State>) -> Vec<String> {
    let s = snapshot(h);
    let t = s.project.toolpath("t1").unwrap().1;
    let one = |e: &ParamMap| PValue::Table(e.clone()).to_toml();
    t.tool_list().unwrap_or_default().iter().map(one).collect()
}

/// Two clicks on a selected pocket: **Add tool**, and the second tool if it
/// is not to be the one proposed. No tab to look for.
#[test]
fn a_pocket_gets_a_second_tool_in_the_inspector() {
    let mut h = one_tool();
    let before = snapshot(&mut h).project.clone();
    press(&mut h, "Add tool");
    // The list is in view, whatever tab was.
    h.get_by_role_and_label(Role::ComboBox, "Tool 1");
    let r = snapshot(&mut h).revision;
    choose(
        &mut h,
        "Tool 1",
        "Starter tools: Flat 12 mm, 12 mm flat end mill",
    );
    newer(&mut h, r);
    let first = "{ tool = \"fluut/starter#flat-12\", step_down = 4.0, stepover = 2.4 }";
    let second = "{ tool = \"shop#flat-6\" }";
    assert_eq!(list(&mut h), [first, second]);
    // A value of the second tool.
    let r = snapshot(&mut h).revision;
    enter(&mut h, "Stepover of tool 2", "tool.diameter/4");
    newer(&mut h, r);
    let second = "{ tool = \"shop#flat-6\", stepover = 1.5 }";
    assert_eq!(list(&mut h), [first, second]);
    // Three steps back.
    for _ in 0..3 {
        press(&mut h, "Undo");
    }
    assert_eq!(snapshot(&mut h).project, before);
    h.get_by_role_and_label(Role::ComboBox, "Tool");
}

#[test]
fn tools_are_moved_and_taken_out_with_the_buttons_beside_them() {
    let mut h = with(TWO);
    row(&h, "Pocket").click();
    h.run_steps(3);
    let tab = |h: &mut Harness<'static, State>| {
        app(h).ui.inspector_tab = 0;
        h.run_steps(2);
    };
    tab(&mut h);
    let (a, b) = (
        "{ tool = \"fluut/starter#flat-12\" }",
        "{ tool = \"shop#flat-6\" }",
    );
    // The first cannot go up, nor the last down.
    for name in ["Move tool 1 up", "Move tool 2 down"] {
        let n = h.get_by_role_and_label(Role::Button, name);
        assert!(n.accesskit_node().is_disabled(), "{name}");
    }
    press(&mut h, "Move tool 1 down");
    assert_eq!(list(&mut h), [b, a]);
    // Said at once, in the list and with the messages.
    let said = h.query_all_by_label_contains("larger than the one before it");
    assert!(said.count() >= 2);
    press(&mut h, "Move tool 2 up");
    assert_eq!(list(&mut h), [a, b]);
    press(&mut h, "Add tool");
    assert_eq!(list(&mut h), [a, b, b]);
    press(&mut h, "Remove tool 1");
    assert_eq!(list(&mut h), [b, b]);
    // Of two the one that stays is the tool of the toolpath.
    press(&mut h, "Remove tool 1");
    assert!(list(&mut h).is_empty());
    let s = snapshot(&mut h);
    assert_eq!(s.project.toolpath("t1").unwrap().1.tool, "shop#flat-6");
    h.get_by_role_and_label(Role::ComboBox, "Tool");
}

/// The menu of the row and the palette have the same commands (#27).
#[test]
fn the_menu_and_the_palette_change_the_number_of_tools_too() {
    let mut h = one_tool();
    row(&h, "Pocket").click_secondary();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Add tool");
    newer(&mut h, r);
    assert_eq!(list(&mut h).len(), 2);
    row(&h, SECOND).click_secondary();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    click_menu(&mut h, "Use one tool");
    newer(&mut h, r);
    assert!(list(&mut h).is_empty());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run_steps(3);
    h.event(egui::Event::Text("add tool".into()));
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    h.key_press(egui::Key::Enter);
    newer(&mut h, r);
    assert_eq!(list(&mut h).len(), 2);
}

/// A feed that an entry of the list has no place for is not dropped in
/// silence.
#[test]
fn a_typed_plunge_feed_that_a_list_cannot_have_is_named() {
    let mut h = one_tool();
    let e =
        fluut_model::edit::Edit::set_toolpath_field("t1", "tool_params.feed.plunge", Some("50.0"));
    let r = snapshot(&mut h).revision;
    app(&mut h).jobs.edit(crate::jobs::Edit::Model(e));
    newer(&mut h, r);
    press(&mut h, "Add tool");
    let note = "in a list of tools they come from the cutting data of each tool: Plunge feed";
    h.get_by_label_contains(note);
    menu(&mut h, "Use one tool");
    press(&mut h, "Add tool");
    assert!(h.query_by_label_contains(note).is_none());
}

/// The places left in the corners by the toolpath `id`, as its message says.
fn left_in(h: &mut Harness<'static, State>, id: &str) -> Vec<[f64; 3]> {
    let s = snapshot(h);
    let d = s.diagnostics(id).iter().find(|d| d.message.contains(LEFT));
    d.expect("the message").marks.places.to_vec()
}

const LEFT: &str = "is left in 4 places";

/// Clicks the message in the tab with the messages, or in the inspector.
fn click_message(h: &mut Harness<'static, State>, inspector: bool) {
    let mut all: Vec<_> = h.query_all_by_label_contains(LEFT).collect();
    all.sort_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    let i = if inspector { all.len() - 1 } else { 0 };
    all[i].click();
    drop(all);
    h.run_steps(3);
}

fn marks(h: &mut Harness<'static, State>) -> Vec<(egui::Pos2, bool)> {
    app(h).view.place_marks.clone()
}

/// The view shows `p` in its middle, marked as the one looked at, and marks
/// the three others.
fn looks_at(h: &mut Harness<'static, State>, p: [f64; 3]) {
    let at = app(h).view.camera.target;
    let want = glam::Vec3::from(p.map(|v| v as f32));
    assert!((at - want).length() < 1e-3, "{at} {p:?}");
    let marks = marks(h);
    assert_eq!(marks.len(), 4);
    let view = h.get_by_label("3-D viewport").rect();
    let chosen: Vec<_> = marks.iter().filter(|m| m.1).collect();
    assert_eq!(chosen.len(), 1);
    assert!(
        chosen[0].0.distance(view.center()) < 1.0,
        "{chosen:?} {view:?}"
    );
}

/// The places that no tool reaches are marked in the view while the toolpath
/// is selected. A click on the message goes to the first of them, and the
/// next click to the next.
#[test]
fn a_click_on_the_message_goes_to_what_is_left_in_the_corners() {
    let mut h = calculated(TWO);
    let places = left_in(&mut h, "t1");
    assert_eq!(places.len(), 4);
    app(&mut h).ui.select(Selection::None);
    h.run_steps(3);
    assert!(marks(&mut h).is_empty());
    for i in [0, 1, 2, 3, 0] {
        click_message(&mut h, false);
        looks_at(&mut h, places[i]);
        assert_eq!(app(&mut h).ui.selection, Selection::Toolpath("t1".into()));
    }
    // One tool of it: the places are still those of the toolpath.
    row(&h, SECOND).click();
    h.run_steps(3);
    assert_eq!(marks(&mut h).len(), 4);
    // In the inspector too.
    app(&mut h).ui.select_toolpath("t1");
    h.run_steps(3);
    click_message(&mut h, true);
    looks_at(&mut h, places[1]);
    // Without the result nobody knows any more.
    app(&mut h).ui.inspector_tab = 0;
    h.run_steps(3);
    press(&mut h, "Remove tool 1");
    assert!(marks(&mut h).is_empty());
}

/// The same in the 2D view of a Sheet.
#[test]
fn the_places_left_are_marked_in_the_2d_view() {
    let file = super::lock::copy_of("sheet", "corners_left");
    let mut text = std::fs::read_to_string(&file).unwrap().replace('\r', "");
    for (from, to) in [
        (
            "\"contour_2d\"\n  tool = \"shop#flat-6\"\n",
            "\"pocket_2d\"\n",
        ),
        (
            "ref = \"stock_bottom\", offset = -0.2",
            "ref = \"stock_top\", offset = -2",
        ),
        (
            "tabs = { mode = \"count\", count = 4, width = 6, height = 2 }",
            "tools = [{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\" }]",
        ),
    ] {
        assert!(text.contains(from), "{from}");
        text = text.replacen(from, to, 1);
    }
    std::fs::write(&file, text).unwrap();
    let mut h = harness();
    h.step();
    open(&mut h, file);
    app(&mut h).jobs.calculate(CalcTargets::All);
    settle(&mut h);
    let places = left_in(&mut h, "t3");
    for p in &places[..2] {
        click_message(&mut h, false);
        assert!(app(&mut h).view.camera.flat);
        looks_at(&mut h, *p);
    }
}

/// The tools for the flat areas of a V-carving come with the same button, and
/// the V tool stays (#146).
#[test]
fn a_v_carving_gets_an_end_mill_beside_its_v_tool() {
    let mut h = harness();
    h.step();
    open(&mut h, project("vcarve"));
    h.run_steps(2);
    row(&h, "V-carve lettering").click();
    h.run_steps(3);
    tool_tab(&mut h);
    let before = snapshot(&mut h).project.clone();
    press(&mut h, "Add tool");
    let first = "{ tool = \"fluut/starter#flat-6\" }";
    assert_eq!(list(&mut h), [first]);
    h.get_by_label("Tools for the flat areas: 1");
    h.get_by_role_and_label(Role::ComboBox, "V tool");
    h.get_by_role_and_label(Role::ComboBox, "Tool 1");
    let r = snapshot(&mut h).revision;
    enter(&mut h, "Stepover of tool 1", "tool.diameter/4");
    newer(&mut h, r);
    assert_eq!(
        list(&mut h),
        ["{ tool = \"fluut/starter#flat-6\", stepover = 1.5 }"]
    );
    // The way back leaves the V tool alone.
    press(&mut h, "Remove tool 1");
    assert_eq!(snapshot(&mut h).project, before);
    h.get_by_role_and_label(Role::ComboBox, "Tool");
}

/// The ridges that the stepover of the V tool leaves stand under it.
#[test]
fn the_ridges_of_a_v_tool_stand_under_its_stepover() {
    let mut h = harness();
    h.step();
    open(&mut h, project("vcarve"));
    h.run_steps(2);
    row(&h, "V-carve lettering").click();
    h.run_steps(3);
    app(&mut h).ui.inspector_tab = (fluut_model::Group::ALL.iter())
        .position(|g| *g == fluut_model::Group::Passes)
        .unwrap();
    h.run_steps(2);
    let r = snapshot(&mut h).revision;
    enter(&mut h, "Stepover", "0.6");
    newer(&mut h, r);
    h.run_steps(3);
    h.get_by_label_contains("Ridges on a flat area: up to 0.2 mm high");
}
