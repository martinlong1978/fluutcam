// SPDX-License-Identifier: MIT OR Apache-2.0

//! A toolpath with several tools in the window (#144): its rows in the
//! Browser, its clips on the timeline, its messages and its editor.

use super::editing::{click_menu, newer};
use super::*;
use crate::session::ToolpathStatus;
use crate::session::tests::plans::{TWO, plan_file};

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
