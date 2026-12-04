// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Orientation section of the Setup inspector and the axis triad of
//! the viewport: section headings (#16), Pick beside its combo (#17), a
//! click on an axis of the triad picks it (#18) and the axis labels (#19).

use super::editing::{gpu_harness, newer};
use super::*;
use crate::vm::pick::{PickMode, SetupPick};
use egui::accesskit::Role;
use fluut_model::project::{AxisDir, AxisPick, Orientation};

/// `project` opened on the Setup stage, with Setup `s1` selected after
/// the edits `(key, text)`.
fn setup_of(h: &mut Harness<'static, State>, project_name: &str, edits: &[(&str, &str)]) {
    open(h, project(project_name));
    stage(h, "SETUP");
    // A rotary or indexed kind needs a machine with a rotary axis (#95).
    let rotary = edits
        .iter()
        .any(|(k, t)| *k == "kind" && (*t == "rotary" || *t == "indexed"));
    let machine = [("machine", "fluut/generic-4axis-router@1")];
    let first: &[(&str, &str)] = if rotary { &machine } else { &[] };
    for (key, text) in first.iter().chain(edits) {
        let s = snapshot(h);
        let e = if *key == "machine" {
            // The project's machine, as the title bar sets it.
            fluut_model::edit::Edit::SetMachine((*text).into())
        } else {
            crate::vm::setup::setup_edit(&s, "s1", key, text).unwrap()
        };
        let r = s.revision;
        app(h).jobs.edit(crate::jobs::Edit::Model(e));
        newer(h, r);
    }
    app(h).ui.selection = Selection::Setup("s1".into());
    h.run_steps(3);
}

fn combo(h: &Harness<'static, State>, label: &str) -> egui::Rect {
    h.get_by_role_and_label(Role::ComboBox, label).rect()
}

/// The Pick or Done button on the row of `r`.
fn pick_beside(h: &Harness<'static, State>, r: egui::Rect) -> egui::Rect {
    h.get_all_by_role(Role::Button)
        .map(|n| n.rect())
        .filter(|b| (b.center().y - r.center().y).abs() < 2.0 && b.left() >= r.right())
        .min_by(|a, b| a.left().total_cmp(&b.left()))
        .unwrap_or_else(|| panic!("no button on the row of {r:?}"))
}

#[test]
fn group_headings_are_headings_with_their_rows_under_them() {
    let mut h = harness();
    h.step();
    setup_of(&mut h, "block", &[]);
    let general = h.get_by_role_and_label(Role::Heading, "Setup").rect();
    for name in ["Setup", "Bodies", "Orientation", "Stock", "Work zero"] {
        h.get_by_role_and_label(Role::Heading, name);
    }
    let head = h.get_by_role_and_label(Role::Heading, "Orientation").rect();
    // A heading spans the panel; it is not in the label column.
    assert!(
        head.width() > 200.0,
        "the heading spans the width: {head:?}"
    );
    assert!((head.width() - general.width()).abs() < 1.0);
    // Its rows come under it, and the value column lines up with the
    // other groups'.
    let tool = combo(&h, "Tool axis (up)");
    let x = combo(&h, "X axis");
    assert!(tool.top() > head.bottom() && x.top() > tool.bottom());
    let kind = combo(&h, "Kind");
    let stock = combo(&h, "Type");
    for r in [tool, x, stock] {
        assert!((r.left() - kind.left()).abs() < 1.0, "{r:?} vs {kind:?}");
    }
}

#[test]
fn pick_sits_beside_each_direction_combo() {
    let mut h = harness();
    h.step();
    setup_of(&mut h, "block", &[]);
    let rows = ["Tool axis (up)", "X axis"];
    let combos: Vec<egui::Rect> = rows.iter().map(|l| combo(&h, l)).collect();
    let picks: Vec<egui::Rect> = combos.iter().map(|c| pick_beside(&h, *c)).collect();
    assert!((combos[0].width() - combos[1].width()).abs() < 1.0);
    assert!((picks[0].left() - picks[1].left()).abs() < 1.0);
    // The rotary kind: the rotary axis and A = 0.
    let mut h = harness();
    h.step();
    setup_of(&mut h, "plate", &[("kind", "rotary")]);
    h.get_by_role_and_label(Role::Heading, "Orientation");
    let rotary = combo(&h, "Model axis along A\u{a0}(X)");
    let zero = combo(&h, "A = 0 toward");
    let (p, q) = (pick_beside(&h, rotary), pick_beside(&h, zero));
    assert!((rotary.width() - zero.width()).abs() < 1.0);
    assert!((p.left() - q.left()).abs() < 1.0);
    // Clicking it starts the pick of that row.
    let b = h
        .get_all_by_label("Pick")
        .find(|n| (n.rect().center().y - zero.center().y).abs() < 2.0)
        .unwrap();
    b.click();
    h.run_steps(2);
    assert_eq!(
        app(&mut h).ui.pick.as_ref().and_then(|p| p.setup.clone()),
        Some(("s1".to_owned(), SetupPick::AZero))
    );
    // Done takes the place of Pick, on the same row.
    let done = h.get_by_label("Done").rect();
    assert!((done.center().y - zero.center().y).abs() < 2.0);
}

#[test]
fn the_bodies_pick_sits_beside_all_bodies() {
    let mut h = harness();
    h.step();
    setup_of(&mut h, "plate", &[]);
    let all = h.get_by_role_and_label(Role::CheckBox, "All bodies").rect();
    pick_beside(&h, all);
}

#[test]
fn the_viewport_axes_are_labelled() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: the axis labels are skipped");
        return;
    };
    h.step();
    setup_of(&mut h, "block", &[]);
    let view = h.get_by_label("3-D viewport").rect();
    let t = app(&mut h).view.triad.clone();
    let names: Vec<&str> = t.arms.iter().map(|a| a.label.as_str()).collect();
    assert_eq!(names, ["X", "Y", "Z"]);
    for a in &t.arms {
        assert!(view.contains(a.label_at), "{a:?} in {view:?}");
    }
}

/// Clicks the middle of the arm of the triad that picks `dir`.
fn click_arm(h: &mut Harness<'static, State>, dir: AxisDir) {
    let arm = app(h)
        .view
        .triad
        .arms
        .iter()
        .find(|a| a.pick == Some(dir))
        .cloned()
        .unwrap_or_else(|| panic!("no arm for {dir:?}"));
    let at = arm.from + (arm.to - arm.from) * 0.7;
    h.hover_at(at);
    h.run_steps(2);
    assert_eq!(app(h).view.triad.hover, Some(dir), "the arm is hovered");
    assert_eq!(
        app(h).ui.pick.as_ref().unwrap().hover,
        None,
        "the model under the arm is not"
    );
    h.drag_at(at);
    h.run_steps(1);
    h.drop_at(at);
    h.run_steps(2);
}

#[test]
fn a_click_on_an_axis_of_the_triad_picks_that_direction() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: the triad pick is skipped");
        return;
    };
    h.step();
    setup_of(&mut h, "block", &[]);
    // Without a pick: X, Y and Z of W, labelled, and none picks.
    let labels: Vec<String> = app(&mut h)
        .view
        .triad
        .arms
        .iter()
        .map(|a| a.label.clone())
        .collect();
    assert_eq!(labels, ["X", "Y", "Z"]);
    assert!(app(&mut h).view.triad.arms.iter().all(|a| a.pick.is_none()));
    // Pick the X axis: the arms are the model's, both ways.
    app(&mut h).ui.pick = Some(PickMode::for_setup("s1", SetupPick::XAxis));
    h.run_steps(3);
    assert_eq!(app(&mut h).view.triad.arms.len(), 6);
    let r = snapshot(&mut h).revision;
    click_arm(&mut h, AxisDir::NegY);
    newer(&mut h, r);
    assert_eq!(
        snapshot(&mut h).project.setup("s1").unwrap().orientation,
        Some(Orientation::ThreeAxis {
            tool_axis: AxisPick::Axis(AxisDir::PosZ),
            x_axis: AxisPick::Axis(AxisDir::NegY),
        })
    );
    h.run_steps(2);
    assert!(app(&mut h).ui.pick.is_none(), "one value, one pick");
    let shown = h.get_by_role_and_label(Role::ComboBox, "X axis").value();
    assert_eq!(shown.as_deref(), Some("-Y of the model"));
}
