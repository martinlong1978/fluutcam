// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::{Edit as JobEdit, Jobs};
use crate::session::tests::opened;
use crate::vm::Selection;
use crate::vm::inspector::InspectorVm;
use fluut_model::Sel;
use std::sync::Arc;

/// The model edit of a pick, as the worker makes it from `s`.
fn made(s: &Snapshot, e: Result<JobEdit, String>) -> Result<fluut_model::edit::Edit, String> {
    let JobEdit::Change(c) = e? else {
        panic!("a change");
    };
    match c.edit(s)? {
        Some(JobEdit::Model(e)) => Ok(e),
        other => panic!("{other:?}"),
    }
}

fn setup_pick_edit(
    s: &Snapshot,
    id: &str,
    role: SetupPick,
    sel: &Sel,
) -> Result<fluut_model::edit::Edit, String> {
    made(s, setup_pick_change(s, id, role, sel))
}

fn setup_axis_edit(
    s: &Snapshot,
    id: &str,
    role: SetupPick,
    dir: AxisDir,
) -> Result<fluut_model::edit::Edit, String> {
    made(s, setup_axis_change(s, id, role, dir))
}

fn vm(s: &Snapshot, id: &str) -> SetupVm {
    vm_for(s, id, "fluut/linuxcnc")
}

/// The Setup's inspector with `post` chosen for Post.
fn vm_for(s: &Snapshot, id: &str, post: &str) -> SetupVm {
    match InspectorVm::new(Some(s), &Selection::Setup(id.into()), post) {
        InspectorVm::Setup(v) => v,
        other => panic!("{other:?}"),
    }
}

fn apply(j: &mut Jobs, key: &str, text: &str) -> Arc<Snapshot> {
    let s = j.snapshot.clone().unwrap();
    j.edit(JobEdit::Model(setup_edit(&s, "s1", key, text).unwrap()));
    j.wait_snapshot().unwrap()
}

/// Puts the project on `machine` (#95: every Setup uses it).
fn on_machine(j: &mut Jobs, machine: &str) -> Arc<Snapshot> {
    j.edit(JobEdit::Model(fluut_model::edit::Edit::SetMachine(
        machine.into(),
    )));
    j.wait_snapshot().unwrap()
}

fn undo(j: &mut Jobs) -> Arc<Snapshot> {
    j.undo();
    j.wait();
    j.snapshot.clone().unwrap()
}

#[test]
fn rows_show_the_setup_in_the_project_unit() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s1");
    assert_eq!(v.title, "Top");
    assert_eq!(v.row("name").unwrap().value, "Top");
    let RowWidget::Choice(kinds) = &v.row("kind").unwrap().widget else {
        panic!()
    };
    assert_eq!(kinds.len(), 3);
    assert_eq!(v.row("kind").unwrap().value, "three_axis");
    assert_eq!(v.row("stock.kind").unwrap().value, "margin");
    assert_eq!(v.row("stock.margin.0").unwrap().value, "5");
    assert_eq!(v.row("zero.choice").unwrap().value, "top.front_left");
    assert_eq!(v.row("clearance.offset").unwrap().value, "10");
    assert!(v.row("clearance.radius").is_none());
    let ids: Vec<&str> = v.groups.iter().map(|g| g.id).collect();
    assert_eq!(
        ids,
        [
            "setup-general",
            "setup-bodies",
            "setup-orientation",
            "setup-stock",
            "setup-zero",
            "setup-clearance",
            "setup-fixtures",
            "setup-geometry"
        ]
    );
}

#[test]
fn the_machine_list_comes_from_the_library() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    assert!(s.machines.iter().any(|m| !m.rotary));
    assert!(
        s.machines
            .iter()
            .any(|m| m.reference == "fluut/generic-3axis-router@1"
                && m.name == "Generic 3-axis router"),
        "{:?}",
        s.machines
    );
    // The Setup has no machine row: it uses the project's (#95).
    assert!(vm(&s, "s1").row("machine").is_none());
}

#[test]
fn stock_margin_changes_the_scene_and_undoes() {
    let mut j = opened("block");
    let before = j.snapshot.clone().unwrap();
    let b0 = before.scenes["s1"].stock.unwrap();
    let s = apply(&mut j, "stock.margin.0", "12");
    let b1 = s.scenes["s1"].stock.unwrap();
    assert!(((b1.max[0] - b1.min[0]) - (b0.max[0] - b0.min[0]) - 14.0).abs() < 1e-3);
    assert_eq!(vm(&s, "s1").row("stock.margin.0").unwrap().value, "12");
    assert_eq!(vm(&s, "s1").row("stock.margin.1").unwrap().value, "5");
    let s = undo(&mut j);
    assert_eq!(s.project, before.project);
    assert_eq!(s.scenes["s1"].stock.unwrap(), b0);
}

#[test]
fn switching_to_a_size_keeps_the_stock_box() {
    let mut j = opened("block");
    let b0 = j.snapshot.as_ref().unwrap().scenes["s1"].stock.unwrap();
    let s = apply(&mut j, "stock.kind", "size");
    let v = vm(&s, "s1");
    assert_eq!(v.row("stock.kind").unwrap().value, "size");
    let b1 = s.scenes["s1"].stock.unwrap();
    for i in 0..3 {
        assert!(((b1.max[i] - b1.min[i]) - (b0.max[i] - b0.min[i])).abs() < 1e-2);
    }
    let s = apply(&mut j, "stock.size.2", "40");
    let b = s.scenes["s1"].stock.unwrap();
    assert!((b.max[2] - b.min[2] - 40.0).abs() < 1e-3);
}

#[test]
fn work_zero_moves_the_scene() {
    let mut j = opened("block");
    let s = apply(&mut j, "zero.choice", "top_centre");
    let b = s.scenes["s1"].stock.unwrap();
    assert!((b.max[0] + b.min[0]).abs() < 1e-3, "{b:?}");
    assert!(b.max[2].abs() < 1e-3);
    let s = apply(&mut j, "zero.choice", "bottom.back_right");
    let b = s.scenes["s1"].stock.unwrap();
    assert!(b.max[0].abs() < 1e-3 && b.max[1].abs() < 1e-3 && b.min[2].abs() < 1e-3);
    let s = apply(&mut j, "zero.choice", "point");
    assert_eq!(vm(&s, "s1").row("zero.point.1").unwrap().value, "0");
    let s = apply(&mut j, "zero.point.1", "7");
    assert_eq!(vm(&s, "s1").row("zero.point.1").unwrap().value, "7");
}

#[test]
fn entries_take_expressions_and_refuse_nonsense() {
    let mut j = opened("block");
    let s = apply(&mut j, "clearance.offset", "1/4in");
    assert_eq!(vm(&s, "s1").row("clearance.offset").unwrap().value, "6.35");
    assert!(setup_edit(&s, "s1", "stock.margin.0", "wide").is_err());
    assert!(setup_edit(&s, "s1", "stock.margin.0", "-1").is_err());
    assert!(setup_edit(&s, "s1", "name", "  ").is_err());
    assert!(setup_edit(&s, "s1", "no.such", "1").is_err());
}

#[test]
fn name_material_and_offset() {
    let mut j = opened("block");
    apply(&mut j, "name", "Flip");
    // One machine per project (#95): a Setup has no machine row.
    assert!(
        vm(j.snapshot.as_ref().unwrap(), "s1")
            .row("machine")
            .is_none()
    );
    assert!(setup_edit(j.snapshot.as_ref().unwrap(), "s1", "machine", "x@1").is_err());
    apply(&mut j, "work_offset", "G55");
    let s = apply(&mut j, "material", "");
    let st = s.project.setup("s1").unwrap();
    assert_eq!(st.name, "Flip");
    assert_eq!(st.work_offset.as_deref(), Some("G55"));
    assert_eq!(st.material, None);
    // Each was one undo step.
    let s = undo(&mut j);
    assert_eq!(
        s.project.setup("s1").unwrap().material.as_deref(),
        Some("MDF")
    );
    let s = undo(&mut j);
    assert_eq!(s.project.setup("s1").unwrap().work_offset, None);
}

/// The work offset list holds the offsets the post chosen for Post can
/// write (#82), and the Setup warns of one it cannot.
#[test]
fn the_work_offsets_come_from_the_chosen_post() {
    let mut j = opened("block");
    let choices = |v: &SetupVm| -> Vec<String> {
        let RowWidget::Choice(o) = &v.row("work_offset").unwrap().widget else {
            panic!()
        };
        o.iter().map(|(v, _)| v.clone()).collect()
    };
    let s = j.snapshot.clone().unwrap();
    let six = ["G54", "G55", "G56", "G57", "G58", "G59"];
    assert_eq!(choices(&vm_for(&s, "s1", "fluut/grbl")), six);
    let nine = [&six[..], &["G59.1", "G59.2", "G59.3"]].concat();
    assert_eq!(choices(&vm_for(&s, "s1", "fluut/linuxcnc")), nine);
    let note = |v: &SetupVm| {
        v.diagnostics
            .iter()
            .find(|d| d.code == "setup.work_offset.post")
            .cloned()
    };
    assert_eq!(note(&vm_for(&s, "s1", "fluut/grbl")), None);
    let s = apply(&mut j, "work_offset", "G59.1");
    assert_eq!(note(&vm_for(&s, "s1", "fluut/linuxcnc")), None);
    let v = vm_for(&s, "s1", "fluut/grbl");
    // The value stays shown, after the post's own.
    assert_eq!(choices(&v), [&six[..], &["G59.1"]].concat());
    let d = note(&v).expect("a note");
    assert!(!d.error);
    assert_eq!(
        d.text,
        "The post fluut/grbl cannot write the work offset G59.1: posting with it is refused. \
         Choose one of the post's offsets: G54, G55, G56, G57, G58, G59."
    );
}

#[test]
fn a_child_shows_what_it_inherits_and_resets_it() {
    let mut j = opened("block");
    j.add_setup(SetupKind::ThreeAxis, Some("s1"));
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[1].id.clone();
    let v = vm(&s, &id);
    let r = v.row("zero.choice").unwrap();
    assert_eq!(r.value, INHERIT);
    assert!(r.origin.inherited);
    assert_eq!(r.origin.from.as_deref(), Some("Top"));
    assert_eq!(r.origin.reset, None);
    // `from_previous` is offered to a child, and is what it starts with.
    assert_eq!(v.row("stock.kind").unwrap().value, "from_previous");
    let e = setup_edit(&s, &id, "zero.choice", "top_centre").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let v = vm(&s, &id);
    let r = v.row("zero.choice").unwrap();
    assert_eq!(r.value, "top_centre");
    assert!(!r.origin.inherited);
    // A list resets through its first entry, not a button.
    assert_eq!(r.origin.reset, None);
    let e = setup_edit(&s, &id, "zero.choice", INHERIT).unwrap();
    assert_eq!(e, reset_edit(&id, "zero"));
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert!(s.project.setup(&id).unwrap().zero.is_none());
}

#[test]
fn rotary_setups_offer_cylinder_and_axis_zeros() {
    let mut j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    let v = vm(&s, &id);
    assert_eq!(v.row("stock.kind").unwrap().value, "cylinder");
    assert!(v.row("clearance.radius").is_some());
    assert!(v.row("clearance.offset").is_none());
    let RowWidget::Choice(o) = &v.row("stock.kind").unwrap().widget else {
        panic!()
    };
    assert!(o.iter().all(|(k, _)| k != "margin" && k != "size"), "{o:?}");
    let e = setup_edit(&s, &id, "zero.choice", "at").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert!(vm(&s, &id).row("zero.at").is_some());
    let e = setup_edit(&s, &id, "stock.radius", "30").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(vm(&s, &id).row("stock.radius").unwrap().value, "30");
}

#[test]
fn a_refused_edit_shows_in_the_status_line() {
    let mut j = opened("block");
    j.edit(JobEdit::Model(Edit::set_setup_field(
        "nope",
        "name",
        Some("\"x\""),
    )));
    let s = j.wait_snapshot().unwrap();
    assert!(s.edit_error.is_some());
    let st = crate::vm::status::StatusVm::new(&j);
    assert!(st.failed && st.text.starts_with("Not changed:"), "{st:?}");
}

#[test]
fn a_kind_change_within_the_rotary_class_writes_only_the_kind() {
    let mut j = opened("shaft");
    let id = j.snapshot.as_ref().unwrap().project.setups[0].id.clone();
    let before = j.snapshot.clone().unwrap();
    let e = setup_edit(&before, &id, "kind", "indexed").unwrap();
    assert!(matches!(e, Edit::SetSetupField { .. }), "{e:?}");
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let st = s.project.setup(&id).unwrap();
    assert_eq!(st.kind, Some(SetupKind::Indexed));
    assert_eq!(st.stock, before.project.setup(&id).unwrap().stock);
    assert!(vm(&s, &id).row("index_angle").is_some());
    assert_eq!(undo(&mut j).project, before.project);
}

#[test]
fn a_kind_change_across_classes_is_one_undo_step_and_keeps_the_scene() {
    let mut j = opened("block");
    on_machine(&mut j, "fluut/generic-4axis-router@1");
    let before = j.snapshot.clone().unwrap();
    let s = apply(&mut j, "kind", "rotary");
    let st = s.project.setup("s1").unwrap();
    assert_eq!(st.kind, Some(SetupKind::Rotary));
    assert!(
        matches!(st.stock, Some(StockSpec::Cylinder { .. })),
        "{:?}",
        st.stock
    );
    assert!(matches!(st.zero, Some(ZeroSpec::OnAxis { .. })));
    let v = vm(&s, "s1");
    assert_eq!(v.row("stock.kind").unwrap().value, "cylinder");
    assert!(v.row("zero.choice").is_some() && v.row("clearance.radius").is_some());
    // The pocket is not a rotary type: it keeps its place and says why.
    assert!(
        s.diagnostics["t1"].iter().any(|d| d.is_error()),
        "{:?}",
        s.diagnostics["t1"]
    );
    // And back: a block with the default margin, then undo twice.
    let s = apply(&mut j, "kind", "three_axis");
    assert!(matches!(
        s.project.setup("s1").unwrap().stock,
        Some(StockSpec::Block {
            margin: Some(_),
            ..
        })
    ));
    assert!(!s.diagnostics["t1"].iter().any(|d| d.is_error()));
    undo(&mut j);
    let s = undo(&mut j);
    assert_eq!(s.project, before.project);
}

#[test]
fn a_rotary_kind_is_refused_for_a_machine_without_a_rotary_axis() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let e = setup_edit(&s, "s1", "kind", "rotary").unwrap_err();
    assert!(
        e.contains("Generic 3-axis router") && e.contains("change the project machine first"),
        "{e}"
    );
    assert!(setup_edit(&s, "s1", "kind", "nonsense").is_err());
}

fn bounds_of(s: &Snapshot, id: &str) -> crate::scene::Bounds {
    s.scenes[id].stock.unwrap()
}

#[test]
fn bodies_are_checked_one_by_one_and_undone() {
    let mut j = opened("plate");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s1");
    assert_eq!(v.row("bodies.all").unwrap().value, "true");
    assert_eq!(v.row("bodies.all").unwrap().pick, Some(SetupPick::Bodies));
    assert_eq!(v.row("bodies.b-g1.2").unwrap().label, "POCKET (b-g1.2)");
    let all_edges = s.scenes["s1"].edge_ids.len();
    let s = apply(&mut j, "bodies.b-g1.2", "false");
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies, Some(vec!["b-g1.1".to_owned()]));
    assert!(s.scenes["s1"].edge_ids.len() < all_edges);
    let v = vm(&s, "s1");
    assert_eq!(v.row("bodies.all").unwrap().value, "false");
    assert_eq!(v.row("bodies.b-g1.2").unwrap().value, "false");
    // The last body stays.
    let e = setup_edit(&s, "s1", "bodies.b-g1.1", "false").unwrap_err();
    assert!(e.contains("one body"), "{e}");
    // Checking it again is "all bodies" again, with no geometry key.
    let s = apply(&mut j, "bodies.b-g1.2", "true");
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
    assert_eq!(s.scenes["s1"].edge_ids.len(), all_edges);
    undo(&mut j);
    let s = undo(&mut j);
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
    // All bodies written out, and back to all.
    let s = apply(&mut j, "bodies.all", "false");
    assert_eq!(
        s.project
            .setup("s1")
            .unwrap()
            .geometry
            .as_ref()
            .unwrap()
            .bodies,
        Some(vec!["b-g1.1".to_owned(), "b-g1.2".to_owned()])
    );
    let s = apply(&mut j, "bodies.all", "true");
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
}

#[test]
fn stock_from_a_body_is_the_bounds_of_a_body_the_setup_does_not_machine() {
    let mut j = opened("plate");
    apply(&mut j, "bodies.b-g1.2", "false");
    let s = apply(&mut j, "stock.kind", "body");
    assert_eq!(
        s.project.setup("s1").unwrap().stock,
        Some(StockSpec::Body {
            body: "b-g1.2".into()
        })
    );
    let v = vm(&s, "s1");
    assert_eq!(v.row("stock.kind").unwrap().value, "body");
    assert_eq!(v.row("stock.body").unwrap().value, "b-g1.2");
    assert_eq!(
        v.row("stock.body").unwrap().pick,
        Some(SetupPick::StockBody)
    );
    // The scene still holds the machined body, and the stock is the other's box.
    assert!(!s.scenes["s1"].edge_ids.is_empty());
    assert!(
        s.scenes["s1"]
            .edge_ids
            .iter()
            .all(|e| e.starts_with("e-g1.1."))
    );
    let pocket = s.all_bodies.as_ref().unwrap();
    let b = bounds_of(&s, "s1");
    assert!(b.max[0] - b.min[0] > 0.0 && pocket.bounds.is_some());
    // The stock body is never machined, even when the Setup takes all
    // bodies; choosing the other body in the dropdown moves the stock.
    let s = apply(&mut j, "bodies.all", "true");
    assert!(
        s.scenes["s1"]
            .edge_ids
            .iter()
            .all(|e| e.starts_with("e-g1.1."))
    );
    let e = setup_edit(&s, "s1", "stock.body", "b-g1.1").unwrap();
    j.edit(JobEdit::Model(e));
    let s2 = j.wait_snapshot().unwrap();
    assert_eq!(
        s2.project.setup("s1").unwrap().stock,
        Some(StockSpec::Body {
            body: "b-g1.1".into()
        })
    );
    assert_ne!(bounds_of(&s2, "s1"), b);
    assert!(
        s2.scenes["s1"]
            .edge_ids
            .iter()
            .all(|e| e.starts_with("e-g1.2."))
    );
    undo(&mut j);
    undo(&mut j);
    undo(&mut j);
    let s = undo(&mut j);
    assert!(matches!(
        s.project.setup("s1").unwrap().stock,
        Some(StockSpec::Block { .. })
    ));
}

#[test]
fn the_orientation_follows_the_axes_and_the_scene_turns_with_it() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s1");
    assert_eq!(v.row("orientation.tool_axis").unwrap().value, "+Z");
    assert_eq!(v.row("orientation.x_axis").unwrap().value, "+X");
    let b0 = bounds_of(&s, "s1");
    // X of the work frame along the model's Y: width and depth swap.
    let s = apply(&mut j, "orientation.x_axis", "+Y");
    assert_eq!(vm(&s, "s1").row("orientation.x_axis").unwrap().value, "+Y");
    let b1 = bounds_of(&s, "s1");
    assert!(((b1.max[0] - b1.min[0]) - (b0.max[1] - b0.min[1])).abs() < 1e-2);
    assert!(((b1.max[1] - b1.min[1]) - (b0.max[0] - b0.min[0])).abs() < 1e-2);
    // Turning the part over: the tool axis is the model's -Z.
    let s = apply(&mut j, "orientation.tool_axis", "-Z");
    assert_eq!(
        vm(&s, "s1").row("orientation.tool_axis").unwrap().value,
        "-Z"
    );
    assert!(
        s.diagnostics["t1"]
            .iter()
            .all(|d| !d.is_error() || d.code != "setup.orientation.pick")
    );
    // Two parallel directions are refused by the frame and say so.
    let s = apply(&mut j, "orientation.x_axis", "-Z");
    assert!(
        vm(&s, "s1")
            .diagnostics
            .iter()
            .any(|d| d.text.contains("orientation"))
            || s.scenes["s1"].faces.is_empty(),
        "{:?}",
        vm(&s, "s1").diagnostics
    );
    for _ in 0..3 {
        undo(&mut j);
    }
    assert_eq!(bounds_of(&j.snapshot.clone().unwrap(), "s1"), b0);
    assert!(setup_edit(&s, "s1", "orientation.tool_axis", "up").is_err());
    assert!(setup_edit(&s, "s1", "orientation.rotary_axis", "+X").is_err());
}

#[test]
fn a_picked_face_is_an_orientation_direction() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let floor = Sel::Face("f-494.10".into());
    let e = setup_pick_edit(&s, "s1", SetupPick::ToolAxis, &floor).unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let v = vm(&s, "s1");
    let r = v.row("orientation.tool_axis").unwrap();
    assert_eq!(r.value, "face:f-494.10");
    let RowWidget::Choice(o) = &r.widget else {
        panic!()
    };
    assert!(
        o.iter()
            .any(|(v, l)| v == "face:f-494.10" && l == "Face f-494.10")
    );
    assert!(!s.scenes["s1"].faces.is_empty());
    // A body is no direction.
    assert!(setup_pick_edit(&s, "s1", SetupPick::XAxis, &Sel::Body("b-494".into())).is_err());
    let s = undo(&mut j);
    assert_eq!(
        vm(&s, "s1").row("orientation.tool_axis").unwrap().value,
        "+Z"
    );
}

#[test]
fn a_rotary_setup_orients_by_its_rotary_axis_and_the_a_zero_direction() {
    let mut j = opened("shaft");
    let id = j.snapshot.as_ref().unwrap().project.setups[0].id.clone();
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, &id);
    assert_eq!(
        v.row("orientation.rotary_axis").unwrap().value,
        "face:f-354.0"
    );
    assert_eq!(v.row("orientation.a_zero_toward").unwrap().value, "+X");
    assert!(v.row("orientation.tool_axis").is_none());
    // The shaft lies along the model's Z, so the default (+Z) is no A = 0.
    assert!(setup_edit(&s, &id, "orientation.a_zero_toward", "").is_err());
    let e = setup_edit(&s, &id, "orientation.a_zero_toward", "+Y").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(
        vm(&s, &id).row("orientation.a_zero_toward").unwrap().value,
        "+Y"
    );
    let e = setup_edit(&s, &id, "orientation.a_zero_toward", "-Y").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(
        vm(&s, &id).row("orientation.a_zero_toward").unwrap().value,
        "-Y"
    );
}

#[test]
fn scale_and_mirror_rows_show_the_model_transform_and_edit_it() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s1");
    let g = v.groups.iter().find(|g| g.id == "setup-geometry").unwrap();
    assert_eq!(g.rows.len(), 4, "scale and three mirrors");
    assert!(v.row("scale.0").is_none());
    assert_eq!(v.row("scale.all").unwrap().value, "1");
    assert_eq!(v.row("mirror.2").unwrap().value, "false");
    assert_eq!(v.row("mirror.0").unwrap().widget, RowWidget::Check);
    let b0 = bounds_of(&s, "s1");
    // A scale of 2 on every axis is one edit and doubles the model.
    let s = apply(&mut j, "scale.all", "2");
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let k = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(k.scale.map(|k| k.map(|n| n.v)), Some([2.0; 3]));
    assert_eq!(k.mirror, None);
    let v = vm(&s, "s1");
    assert_eq!(v.row("scale.all").unwrap().value, "2");
    let b1 = bounds_of(&s, "s1");
    assert!(b1.max[0] - b1.min[0] > 1.5 * (b0.max[0] - b0.min[0]));
    // A mirror in Y keeps the scale; the model's shape is as it was.
    let s = apply(&mut j, "mirror.1", "true");
    let k = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(k.mirror, Some([false, true, false]));
    assert!(k.scale.is_some());
    assert_eq!(vm(&s, "s1").row("mirror.1").unwrap().value, "true");
    // Back to nothing: the field goes away again.
    apply(&mut j, "scale.all", "1");
    let s = apply(&mut j, "mirror.1", "false");
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
    // Each was one undo step.
    undo(&mut j);
    undo(&mut j);
    let s = undo(&mut j);
    assert_eq!(
        s.project
            .setup("s1")
            .unwrap()
            .geometry
            .as_ref()
            .unwrap()
            .mirror,
        None
    );
    let s = undo(&mut j);
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
}

#[test]
fn scale_entries_are_checked_and_bodies_keep_them() {
    let mut j = opened("plate");
    let s = j.snapshot.clone().unwrap();
    assert!(
        setup_edit(&s, "s1", "scale.0", "0")
            .unwrap_err()
            .contains("0")
    );
    assert!(setup_edit(&s, "s1", "scale.1", "abc").is_err());
    assert!(setup_edit(&s, "s1", "scale.3", "2").is_err());
    assert!(setup_edit(&s, "s1", "mirror.7", "true").is_err());
    // A mirror in X, then a body unchecked: the mirror stays.
    apply(&mut j, "mirror.0", "true");
    let s = apply(&mut j, "bodies.b-g1.2", "false");
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies, Some(vec!["b-g1.1".to_owned()]));
    assert_eq!(g.mirror, Some([true, false, false]));
    // And a scale after it keeps the bodies.
    let s = apply(&mut j, "scale.2", "0.5");
    let g = s.project.setup("s1").unwrap().geometry.clone().unwrap();
    assert_eq!(g.bodies, Some(vec!["b-g1.1".to_owned()]));
    assert_eq!(g.scale.map(|k| k[2].v), Some(0.5));
}

#[test]
fn a_rotary_setup_takes_a_body_as_its_stock() {
    let mut j = opened("plate");
    on_machine(&mut j, "fluut/generic-4axis-router@1");
    apply(&mut j, "kind", "rotary");
    apply(&mut j, "bodies.b-g1.2", "false");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s1");
    let RowWidget::Choice(o) = &v.row("stock.kind").unwrap().widget else {
        panic!()
    };
    assert!(o.iter().any(|(k, _)| k == "body"), "{o:?}");
    let s = apply(&mut j, "stock.kind", "body");
    assert_eq!(
        s.project.setup("s1").unwrap().stock,
        Some(StockSpec::Body {
            body: "b-g1.2".into()
        })
    );
    let v = vm(&s, "s1");
    assert_eq!(v.row("stock.body").unwrap().value, "b-g1.2");
    assert_eq!(
        v.row("stock.body").unwrap().pick,
        Some(SetupPick::StockBody)
    );
    // The scene has the bounding cylinder of the body: centred on the axis.
    let b = bounds_of(&s, "s1");
    assert!(b.max[0] > b.min[0], "{b:?}");
    assert!((b.max[1] + b.min[1]).abs() < 1e-3 && (b.max[2] + b.min[2]).abs() < 1e-3);
    assert!(
        !s.scenes["s1"]
            .edge_ids
            .iter()
            .any(|e| e.starts_with("e-g1.2."))
    );
    // Indexed takes it as a box.
    let s = apply(&mut j, "kind", "indexed");
    assert!(bounds_of(&s, "s1").max[0] > 0.0);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
}

#[test]
fn different_scale_factors_are_shown_and_explained() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    // The window sets one factor; a file with one per axis shows them.
    let e = setup_edit(&s, "s1", "scale.0", "2").unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    let v = vm(&s, "s1");
    assert_eq!(v.row("scale.all").unwrap().value, "");
    assert_eq!(v.row("scale.0").unwrap().value, "2");
    assert_eq!(v.row("scale.1").unwrap().value, "1");
    // The solids take equal factors only: the Setup says to use one.
    assert!(
        s.warnings.iter().any(|w| w.message.contains("one factor")),
        "{:?}",
        s.warnings
    );
}

fn fixtures_of(s: &Snapshot, id: &str) -> Option<Vec<fluut_model::project::Fixture>> {
    s.project.setup(id).unwrap().fixtures.clone()
}

fn apply_to(j: &mut Jobs, id: &str, key: &str, text: &str) -> Arc<Snapshot> {
    let s = j.snapshot.clone().unwrap();
    j.edit(JobEdit::Model(setup_edit(&s, id, key, text).unwrap()));
    j.wait_snapshot().unwrap()
}

/// The kinds the Add list of a Setup offers.
fn kinds_to_add(v: &SetupVm) -> Vec<String> {
    let mut o = offered(v, "fixtures.add");
    o.retain(|k| !k.is_empty());
    o
}

#[test]
fn a_three_axis_setup_takes_clamps_and_vises() {
    use fluut_model::project::{Fixture, Opens};
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(kinds_to_add(&vm(&s, "s1")), ["clamp", "vise"]);
    assert_eq!(fixture_points(&s, "s1"), 0);
    for kind in ["chuck", "tailstock"] {
        assert!(setup_edit(&s, "s1", "fixtures.add", kind).is_err());
    }
    let stock = s.scenes["s1"].stock.unwrap();
    // A new clamp stands against the stock, no higher than it.
    let s = apply_to(&mut j, "s1", "fixtures.add", "clamp");
    let Fixture::Clamp { min, max, .. } = fixtures_of(&s, "s1").unwrap()[0].clone() else {
        panic!()
    };
    assert!((min[1].v - f64::from(stock.max[1])).abs() < 0.06);
    assert!((max[2].v - f64::from(stock.max[2])).abs() < 0.06);
    // A new vise closes on the stock, and is drawn as two jaws.
    let s = apply_to(&mut j, "s1", "fixtures.add", "vise");
    assert_eq!(fixture_points(&s, "s1"), 12 + 24);
    let v = vm(&s, "s1");
    assert_eq!(v.row("fixtures.1.remove").unwrap().label, "Vise 2");
    assert_eq!(v.row("fixtures.1.opening").unwrap().value, "");
    assert_eq!(offered(&v, "fixtures.1.opens"), ["X", "Y"]);
    // Nothing turns here.
    for key in ["fixtures.0.turns", "fixtures.1.turns"] {
        assert!(v.row(key).is_none());
        assert_eq!(setup_edit(&s, "s1", key, "false").unwrap_err(), NO_FIELD);
    }
    assert!(
        s.warnings.iter().all(|w| !w.code.contains("fixture")),
        "{:?}",
        s.warnings
    );
    // Every field.
    apply_to(&mut j, "s1", "fixtures.1.opens", "X");
    for (field, text) in [
        ("opening", "70"),
        ("width", "125"),
        ("height", "50"),
        ("thickness", "18"),
        ("depth", "6"),
    ] {
        apply_to(&mut j, "s1", &format!("fixtures.1.{field}"), text);
    }
    let s = j.snapshot.clone().unwrap();
    let Fixture::Vise {
        opens,
        width,
        height,
        thickness,
        depth,
        opening,
        ..
    } = fixtures_of(&s, "s1").unwrap()[1].clone()
    else {
        panic!()
    };
    assert_eq!(opens, Opens::X);
    assert_eq!(opening.map(|o| o.v), Some(70.0));
    let sizes = [width, height, thickness, depth].map(|n| n.v);
    assert_eq!(sizes, [125.0, 50.0, 18.0, 6.0]);
    let s = apply_to(&mut j, "s1", "fixtures.1.opening", "");
    assert_eq!(vm(&s, "s1").row("fixtures.1.opening").unwrap().value, "");
    // The rules of the project file.
    for field in ["opening", "width", "height", "thickness", "depth"] {
        let e = setup_edit(&s, "s1", &format!("fixtures.1.{field}"), "0").unwrap_err();
        assert_eq!(e, "Must be above 0.", "{field}");
    }
    assert!(setup_edit(&s, "s1", "fixtures.1.opens", "Z").is_err());
}

#[test]
fn a_new_vise_closes_on_the_nearest_sides_and_stands_still() {
    use fluut_model::project::{Fixture, Opens};
    let mut j = opened("flipside");
    let s = apply_to(&mut j, "s1", "fixtures.add", "vise");
    let b = s.scenes["s1"].stock.unwrap();
    let Fixture::Vise {
        opens,
        depth,
        turns,
        ..
    } = fixtures_of(&s, "s1").unwrap()[0].clone()
    else {
        panic!()
    };
    let size = [0, 1, 2].map(|a| b.max[a] - b.min[a]);
    assert_eq!(
        opens,
        if size[0] < size[1] {
            Opens::X
        } else {
            Opens::Y
        }
    );
    assert!(depth.v > 0.0 && depth.v < f64::from(size[2]));
    // It stands on the table, so it is not turned with the child's 180
    // degrees; switched on, it is.
    assert!(!turns);
    let row = vm(&s, "s1").row("fixtures.0.turns").unwrap().clone();
    assert_eq!(
        (row.widget, row.value.as_str()),
        (RowWidget::Check, "false")
    );
    let top = |s: &Snapshot, id: &str| fixture_bounds(s, id).max[2];
    for id in ["s1", "s2"] {
        let b = s.scenes[id].stock.unwrap();
        let low = b.min[2] + depth.v as f32;
        assert!((top(&s, id) - low).abs() < 1e-3, "{}", top(&s, id));
    }
    let s = apply_to(&mut j, "s1", "fixtures.0.turns", "true");
    let b = s.scenes["s2"].stock.unwrap();
    assert!(top(&s, "s2") > b.max[2], "{}", top(&s, "s2"));
    // A clamp turns until it is told not to.
    let s = apply_to(&mut j, "s1", "fixtures.add", "clamp");
    assert_eq!(vm(&s, "s1").row("fixtures.1.turns").unwrap().value, "true");
}

#[test]
fn a_rotary_setup_lists_adds_edits_and_removes_fixtures() {
    use fluut_model::project::Fixture;
    let mut j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    let v = vm(&s, &id);
    let g = v.groups.iter().find(|g| g.id == "setup-fixtures").unwrap();
    assert_eq!(g.rows[0].key, "fixtures");
    assert_eq!(g.rows[0].value, "None");
    assert_eq!(g.rows[0].origin, OriginVm::default());
    assert_eq!(kinds_to_add(&v), ["chuck", "tailstock", "clamp", "vise"]);
    // Nothing to remove yet.
    assert!(v.row("fixtures.clear").is_none());
    let before = s.clone();
    let mut now = s;
    for kind in ["chuck", "tailstock", "clamp"] {
        now = apply_to(&mut j, &id, "fixtures.add", kind);
    }
    let list = fixtures_of(&now, &id).unwrap();
    assert_eq!(
        list.iter().map(Fixture::kind).collect::<Vec<_>>(),
        ["chuck", "tailstock", "clamp"]
    );
    // The clamp lies beside the stock, so a rotary Setup's clearance
    // cylinder (radius 25) is inside it: the model says so.
    assert!(
        now.warnings
            .iter()
            .any(|w| w.code == "setup.clearance.index_unsafe"),
        "{:?}",
        now.warnings
    );
    let v = vm(&now, &id);
    assert_eq!(v.row("fixtures").unwrap().value, "3 fixtures");
    assert_eq!(v.row("fixtures.0.remove").unwrap().label, "Chuck 1");
    assert_eq!(v.row("fixtures.1.remove").unwrap().label, "Tailstock 2");
    assert_eq!(v.row("fixtures.2.remove").unwrap().label, "Clamp 3");
    assert_eq!(v.row("fixtures.1.tip_diameter").unwrap().value, "");
    assert!(v.row("fixtures.2.max.2").is_some());
    assert!(v.row("fixtures.clear").is_some());
    // Fields.
    now = apply_to(&mut j, &id, "fixtures.0.diameter", "120");
    let Fixture::Chuck { diameter, .. } = &fixtures_of(&now, &id).unwrap()[0] else {
        panic!()
    };
    assert_eq!(diameter.v, 120.0);
    now = apply_to(&mut j, &id, "fixtures.1.tip_diameter", "8");
    assert_eq!(
        vm(&now, &id).row("fixtures.1.tip_diameter").unwrap().value,
        "8"
    );
    now = apply_to(&mut j, &id, "fixtures.1.tip_diameter", "");
    assert_eq!(
        vm(&now, &id).row("fixtures.1.tip_diameter").unwrap().value,
        ""
    );
    now = apply_to(&mut j, &id, "fixtures.2.max.1", "90");
    let Fixture::Clamp { max, .. } = &fixtures_of(&now, &id).unwrap()[2] else {
        panic!()
    };
    assert_eq!(max[1].v, 90.0);
    // Remove one, then all; with nothing left the field is gone.
    now = apply_to(&mut j, &id, "fixtures.1.remove", "true");
    assert_eq!(
        fixtures_of(&now, &id)
            .unwrap()
            .iter()
            .map(Fixture::kind)
            .collect::<Vec<_>>(),
        ["chuck", "clamp"]
    );
    now = apply_to(&mut j, &id, "fixtures.clear", "true");
    assert_eq!(fixtures_of(&now, &id), None);
    assert_eq!(
        now.project.setup(&id).unwrap(),
        before.project.setup(&id).unwrap()
    );
    // Every edit was one step: nine undos reach the start.
    for _ in 0..9 {
        undo(&mut j);
    }
    assert_eq!(j.snapshot.clone().unwrap().project, before.project);
}

#[test]
fn fixture_entries_follow_the_rules_of_the_project_file() {
    let mut j = opened("shaft");
    let id = j.snapshot.as_ref().unwrap().project.setups[0].id.clone();
    for kind in ["chuck", "tailstock", "clamp"] {
        apply_to(&mut j, &id, "fixtures.add", kind);
    }
    let s = j.snapshot.clone().unwrap();
    let bad = |key: &str, text: &str| setup_edit(&s, &id, key, text).unwrap_err();
    assert_eq!(bad("fixtures.0.diameter", "0"), "Must be above 0.");
    assert_eq!(bad("fixtures.0.length", "-3"), "Must be above 0.");
    assert_eq!(bad("fixtures.1.diameter", "0"), "Must be above 0.");
    assert_eq!(
        bad("fixtures.1.tip_diameter", "-1"),
        "Must not be negative."
    );
    assert!(bad("fixtures.0.diameter", "abc").contains("abc"));
    // A clamp's maximum stays above its minimum on every axis.
    assert_eq!(
        bad("fixtures.2.min.1", "500"),
        "Each maximum must be above its minimum."
    );
    assert_eq!(
        bad("fixtures.2.max.0", "-500"),
        "Each maximum must be above its minimum."
    );
    // A point tip is allowed.
    assert!(setup_edit(&s, &id, "fixtures.1.tip_diameter", "0").is_ok());
    // Keys that are not fields.
    for k in [
        "fixtures.9.remove",
        "fixtures.0.tip_diameter",
        "fixtures.0.colour",
        "fixtures.2.min.3",
        "fixtures.x.length",
        "fixtures.0",
    ] {
        assert_eq!(setup_edit(&s, &id, k, "1").unwrap_err(), NO_FIELD, "{k}");
    }
    assert_eq!(
        setup_edit(&s, &id, "fixtures.add", "magnet").unwrap_err(),
        NO_FIELD
    );
    // A refused entry changed nothing.
    assert_eq!(j.snapshot.clone().unwrap().project, s.project);
}

#[test]
fn a_based_on_setup_shows_inherited_fixtures_and_replaces_or_resets_them() {
    use fluut_model::project::Fixture;
    let mut j = opened("flipside");
    let base = j.snapshot.clone().unwrap();
    // The parent has two fixtures; the child has none of its own.
    apply_to(&mut j, "s1", "fixtures.add", "chuck");
    let s = apply_to(&mut j, "s1", "fixtures.add", "tailstock");
    assert_eq!(fixtures_of(&s, "s2"), None);
    let v = vm(&s, "s2");
    let head = v.row("fixtures").unwrap();
    assert_eq!(head.value, "2 fixtures");
    assert!(head.origin.inherited);
    assert_eq!(head.origin.from.as_deref(), Some("Top"));
    assert_eq!(head.origin.reset, None);
    assert!(v.row("fixtures.local").is_some());
    // The parent shows no origin.
    let p = vm(&s, "s1");
    assert_eq!(p.row("fixtures").unwrap().origin, OriginVm::default());
    assert!(p.row("fixtures.local").is_none());
    // Editing a field of the inherited list writes the whole list to the
    // child, with the change, and leaves the parent alone.
    let s = apply_to(&mut j, "s2", "fixtures.0.length", "33");
    let own = fixtures_of(&s, "s2").unwrap();
    assert_eq!(own.len(), 2);
    let Fixture::Chuck { length, .. } = &own[0] else {
        panic!()
    };
    assert_eq!(length.v, 33.0);
    let Fixture::Chuck { length, .. } = &fixtures_of(&s, "s1").unwrap()[0] else {
        panic!()
    };
    assert_ne!(length.v, 33.0);
    let head = vm(&s, "s2").row("fixtures").unwrap().origin.clone();
    assert!(!head.inherited);
    assert_eq!(head.reset, Some("fixtures"));
    // Reset to inherited drops the child's list.
    j.edit(JobEdit::Model(reset_edit("s2", "fixtures")));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(fixtures_of(&s, "s2"), None);
    // "Remove all" on the child overrides the parent's list with none.
    let s = apply_to(&mut j, "s2", "fixtures.clear", "true");
    assert_eq!(fixtures_of(&s, "s2"), Some(Vec::new()));
    assert_eq!(vm(&s, "s2").row("fixtures").unwrap().value, "None");
    assert_eq!(fixtures_of(&s, "s1").unwrap().len(), 2);
    // A local copy is the same list, written to the child.
    j.edit(JobEdit::Model(reset_edit("s2", "fixtures")));
    j.wait_snapshot().unwrap();
    let s = apply_to(&mut j, "s2", "fixtures.local", "true");
    assert_eq!(fixtures_of(&s, "s2"), fixtures_of(&s, "s1"));
    // All of it undoes to the start.
    for _ in 0..7 {
        undo(&mut j);
    }
    assert_eq!(j.snapshot.clone().unwrap().project, base.project);
}

fn fixture_points(s: &Snapshot, id: &str) -> usize {
    let e = &s.scenes[id].edges;
    e.tag
        .iter()
        .filter(|t| **t == crate::scene::FIXTURE_TAG)
        .count()
        / 2
}

/// The box round the lines of a Setup's fixtures.
fn fixture_bounds(s: &Snapshot, id: &str) -> crate::scene::Bounds {
    let e = &s.scenes[id].edges;
    let pts: Vec<[f32; 3]> = e
        .points
        .iter()
        .zip(&e.tag)
        .filter(|(_, t)| **t == crate::scene::FIXTURE_TAG)
        .map(|(p, _)| *p)
        .collect();
    crate::scene::Bounds::of(&pts)
}

#[test]
fn fixtures_are_drawn_in_the_scene_and_follow_the_index_angle() {
    let mut j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(fixture_points(&s, "s1"), 0);
    let s = apply_to(&mut j, "s1", "fixtures.add", "clamp");
    // A clamp is a box of twelve lines; the child inherits and shows it.
    assert_eq!(fixture_points(&s, "s1"), 12);
    assert_eq!(fixture_points(&s, "s2"), 12);
    let bounds = fixture_bounds;
    let (b1, b2) = (bounds(&s, "s1"), bounds(&s, "s2"));
    // The box is at +Y of the stock at A = 0; at 180 degrees it is at -Y.
    assert!(b1.min[1] > 0.0, "{b1:?}");
    assert!(b2.max[1] < 0.0, "{b2:?}");
    let s = apply_to(&mut j, "s1", "index_angle", "90");
    let b = bounds(&s, "s1");
    // The +Y side goes up to +Z, the way the part's own +Y does.
    assert!(b.min[2] > 0.0 && b.max[1] < 20.0, "{b:?}");
    // A chuck is a drum behind the stock's start.
    let s = apply_to(&mut j, "s1", "fixtures.add", "chuck");
    let stock = s.scenes["s1"].stock.unwrap();
    assert!(bounds(&s, "s1").min[0] < stock.min[0]);
    // Undo takes them off again.
    undo(&mut j);
    undo(&mut j);
    undo(&mut j);
    assert_eq!(fixture_points(&j.snapshot.clone().unwrap(), "s1"), 0);
    // A three_axis Setup does not draw a chuck that its file lists.
    let mut j = opened("block");
    let e = fluut_model::edit::Edit::set_setup_field(
        "s1",
        "fixtures",
        Some("[{ kind = \"chuck\", diameter = 30, length = 10 }]"),
    );
    j.edit(JobEdit::Model(e));
    let s2 = j.wait_snapshot().unwrap();
    assert_eq!(fixture_points(&s2, "s1"), 0);
    // The Setup says why, and lists it so that it can be removed.
    let v = vm(&s2, "s1");
    assert!(
        v.diagnostics
            .iter()
            .any(|d| d.code == "setup.fixtures.ignored"),
        "{:?}",
        v.diagnostics
    );
    assert!(v.row("fixtures.0.remove").is_some());
}

// --- Rotary orientation (#23) ----------------------------------------------

/// The values a Choice row offers.
fn offered(v: &SetupVm, key: &str) -> Vec<String> {
    match &v.row(key).unwrap().widget {
        RowWidget::Choice(o) => o.iter().map(|(v, _)| v.clone()).collect(),
        w => panic!("{w:?}"),
    }
}

/// The shaft's rotary Setup with its rotary axis set to model axis `axis`.
fn shaft_about(axis: &str) -> (Jobs, String) {
    let mut j = opened("shaft");
    let id = j.snapshot.as_ref().unwrap().project.setups[0].id.clone();
    apply_to(&mut j, &id, "orientation.rotary_axis", axis);
    (j, id)
}

fn orientation_of(s: &Snapshot, id: &str) -> Orientation {
    s.project.setup(id).unwrap().orientation.clone().unwrap()
}

#[test]
fn the_rotary_axis_row_names_the_machine_axis_it_is_laid_along() {
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    let v = vm(&s, &id);
    let r = v.row("orientation.rotary_axis").unwrap();
    // The shaft's machine has A parallel to X.
    assert_eq!(r.label, "Model axis along A\u{a0}(X)");
    let help = r.help.as_deref().unwrap();
    assert!(
        help.contains("rotary axis A") && help.contains("turns about X"),
        "{help}"
    );
    let a0 = v.row("orientation.a_zero_toward").unwrap();
    assert!(a0.help.as_deref().unwrap().contains("points up"));
}

#[test]
fn a_zero_offers_only_the_directions_square_to_the_rotary_axis() {
    let (j, id) = shaft_about("+Y");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, &id);
    assert_eq!(v.row("orientation.rotary_axis").unwrap().value, "+Y");
    // +X was square to +Y and stays.
    assert_eq!(v.row("orientation.a_zero_toward").unwrap().value, "+X");
    assert_eq!(
        offered(&v, "orientation.a_zero_toward"),
        ["", "+X", "-X", "+Z", "-Z"]
    );
    // The rotary axis itself offers all six.
    assert_eq!(offered(&v, "orientation.rotary_axis").len(), 6);
    // About +Z the default (+Z) is along the axis and is not offered.
    let (j, id) = shaft_about("+Z");
    let v = vm(j.snapshot.as_ref().unwrap(), &id);
    assert_eq!(
        offered(&v, "orientation.a_zero_toward"),
        ["+X", "-X", "+Y", "-Y"]
    );
}

#[test]
fn a_new_rotary_axis_brings_a_valid_a_zero_in_the_same_undo_step() {
    let (mut j, id) = shaft_about("+Y");
    let before = j.snapshot.clone().unwrap();
    // +X was A = 0; about X it is along the axis: back to the default, +Z.
    let e = setup_edit(&before, &id, "orientation.rotary_axis", "-X").unwrap();
    assert!(matches!(e, Edit::SetSetupField { .. }), "{e:?}");
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert_eq!(
        orientation_of(&s, &id),
        Orientation::Rotary {
            rotary_axis: AxisPick::Axis(AxisDir::NegX),
            a_zero_toward: None,
        }
    );
    assert!(
        s.warnings
            .iter()
            .all(|w| w.code != "setup.orientation.invalid"),
        "{:?}",
        s.warnings
    );
    // About Z the default is along the axis too: the first square axis.
    let s = apply_to(&mut j, &id, "orientation.rotary_axis", "+Z");
    assert_eq!(
        orientation_of(&s, &id),
        Orientation::Rotary {
            rotary_axis: AxisPick::Axis(AxisDir::PosZ),
            a_zero_toward: Some(AxisPick::Axis(AxisDir::PosX)),
        }
    );
    // One undo takes back both directions.
    let s = undo(&mut j);
    assert_eq!(
        orientation_of(&s, &id),
        Orientation::Rotary {
            rotary_axis: AxisPick::Axis(AxisDir::NegX),
            a_zero_toward: None,
        }
    );
    let s = undo(&mut j);
    assert_eq!(s.project, before.project);
}

#[test]
fn an_a_zero_along_the_rotary_axis_is_refused_with_a_message() {
    let (j, id) = shaft_about("+Y");
    let s = j.snapshot.clone().unwrap();
    for text in ["+Y", "-Y"] {
        let e = setup_edit(&s, &id, "orientation.a_zero_toward", text).unwrap_err();
        assert!(e.contains("along the rotary axis"), "{e}");
    }
    // The triad's arrows go the same way.
    assert!(setup_axis_edit(&s, &id, SetupPick::AZero, AxisDir::NegY).is_err());
    assert!(setup_axis_edit(&s, &id, SetupPick::AZero, AxisDir::NegZ).is_ok());
    // About +Z the default is along the axis: clearing A = 0 is refused.
    let (j, id) = shaft_about("+Z");
    let s = j.snapshot.clone().unwrap();
    assert!(setup_edit(&s, &id, "orientation.a_zero_toward", "").is_err());
}

#[test]
fn a_picked_face_or_edge_along_the_rotary_axis_is_refused() {
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    // The shaft turns about its round face: that face lies along the axis.
    let round = Sel::Face("f-354.0".into());
    let e = setup_pick_edit(&s, &id, SetupPick::AZero, &round).unwrap_err();
    assert!(e.contains("along the rotary axis"), "{e}");
    // In W the rotary axis is X: a straight edge along X is refused, a
    // plane facing across the axis is taken.
    let scene = &s.scenes[&id];
    let along_x = |d: &[f32; 3]| d[0].abs() > 0.999;
    let i = scene
        .edge_dirs
        .iter()
        .position(|d| d.as_ref().is_some_and(along_x))
        .unwrap();
    let edge = Sel::Edge(scene.edge_ids[i].clone());
    let e = setup_pick_edit(&s, &id, SetupPick::AZero, &edge).unwrap_err();
    assert!(e.contains("along the rotary axis"), "{e}");
    let i = scene
        .face_dirs
        .iter()
        .zip(&scene.face_kinds)
        .position(|(d, k)| {
            *k == crate::scene::FaceKind::Plane && d.is_some_and(|d| d[0].abs() < 1e-3)
        })
        .unwrap();
    let face = Sel::Face(scene.faces[i].clone());
    assert!(setup_pick_edit(&s, &id, SetupPick::AZero, &face).is_ok());
}

#[test]
fn a_round_face_as_rotary_axis_keeps_the_directions_not_parallel_to_it() {
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    // The shaft's round face lies along a model axis: four are offered.
    let o = offered(&vm(&s, &id), "orientation.a_zero_toward");
    let axes: Vec<&String> = o.iter().filter(|v| !v.is_empty()).collect();
    assert_eq!(axes.len(), 4, "{o:?}");
    assert!(axes.contains(&&"+X".to_owned()));
    // A face tilted off every model axis: all six stay, as the angle says.
    let mut tilted = Snapshot::clone(&s);
    let mut scene = crate::scene::SetupScene::clone(&s.scenes[&id]);
    let i = scene.faces.iter().position(|f| f == "f-354.0").unwrap();
    let k = 1.0 / 3f32.sqrt();
    scene.face_dirs[i] = Some([k, k, k]);
    scene.model_axes = Some([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
    tilted.scenes.insert(id.clone(), Arc::new(scene.clone()));
    let o = offered(&vm(&tilted, &id), "orientation.a_zero_toward");
    assert_eq!(o, ["", "+X", "-X", "+Y", "-Y", "+Z", "-Z"]);
    // Within a degree of a model axis counts as along it.
    scene.face_dirs[i] = Some([0.01, 0.0, 1.0]);
    tilted.scenes.insert(id.clone(), Arc::new(scene));
    let o = offered(&vm(&tilted, &id), "orientation.a_zero_toward");
    assert_eq!(o, ["+X", "-X", "+Y", "-Y"]);
}

#[test]
fn a_machine_with_only_a_rotary_axis_along_y_says_it_is_not_supported() {
    use fluut_core::ops::{MachineChoice, RotaryAxisName};
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    assert!(
        vm(&s, &id)
            .diagnostics
            .iter()
            .all(|d| d.code != "setup.machine.rotary_axis")
    );
    let mut b = Snapshot::clone(&s);
    b.machines.push(MachineChoice {
        reference: "shop/router-b@1".into(),
        name: "Router with B".into(),
        rotary: true,
        rotary_axes: vec![RotaryAxisName {
            name: "B".into(),
            parallel_to: "Y".into(),
        }],
        tool_change: fluut_model::machine::ToolChangeStyle::OneFilePerTool,
    });
    b.project.machine = "shop/router-b@1".into();
    let v = vm(&b, &id);
    let d = v
        .diagnostics
        .iter()
        .find(|d| d.code == "setup.machine.rotary_axis")
        .unwrap();
    assert!(!d.error);
    assert!(
        d.text.contains("axis B") && d.text.contains("about Y") && d.text.contains("not supported"),
        "{}",
        d.text
    );
    // A three-axis Setup on that machine says nothing.
    let st = Arc::make_mut(&mut b.project.setups[0]);
    st.kind = Some(SetupKind::ThreeAxis);
    st.orientation = None;
    st.stock = None;
    st.zero = None;
    st.clearance = None;
    let v = vm(&b, &id);
    assert!(
        v.diagnostics
            .iter()
            .all(|d| d.code != "setup.machine.rotary_axis")
    );
}

/// A post without the machine's rotary axis is refused in posting (#88);
/// the Setup says so before.
#[test]
fn a_setup_that_turns_warns_of_a_post_without_the_axis() {
    let j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    let notes = |s: &Snapshot, id: &str, post: &str| -> Vec<String> {
        let all = vm_for(s, id, post).diagnostics.into_iter();
        all.filter(|d| d.code == "setup.rotary_axis.post")
            .map(|d| d.text)
            .collect()
    };
    let (top, bottom) = (&s.project.setups[0].id, &s.project.setups[1].id);
    assert_eq!(
        notes(&s, bottom, "fluut/grbl"),
        [
            "The post fluut/grbl has no A axis, the machine's rotary axis: posting with it is \
             refused. Choose a post with a rotary A axis."
        ]
    );
    // The top is at 0 degrees: it needs no turn.
    assert!(notes(&s, top, "fluut/grbl").is_empty());
    assert!(notes(&s, bottom, "fluut/linuxcnc-4x").is_empty());
    // The machine calls its axis B.
    let mut b = Snapshot::clone(&s);
    for m in &mut b.machines {
        for a in &mut m.rotary_axes {
            a.name = "B".into();
        }
    }
    assert_eq!(notes(&b, bottom, "fluut/linuxcnc-4x").len(), 1);
}

#[test]
fn a_file_with_an_a_zero_along_the_axis_keeps_its_finding() {
    let mut j = opened("shaft");
    let id = j.snapshot.as_ref().unwrap().project.setups[0].id.clone();
    // Written as a file could hold it, past the inspector's checks.
    j.edit(JobEdit::Model(Edit::set_setup_field(
        &id,
        "orientation",
        Some("{ rotary_axis = \"+Z\", a_zero_toward = \"+Z\" }"),
    )));
    let s = j.wait_snapshot().unwrap();
    assert!(
        s.warnings
            .iter()
            .any(|w| w.code == "setup.orientation.invalid"),
        "{:?}",
        s.warnings
    );
    // The row still shows the value the file holds, and a valid one fixes it.
    let v = vm(&s, &id);
    assert_eq!(v.row("orientation.a_zero_toward").unwrap().value, "+Z");
    assert!(offered(&v, "orientation.a_zero_toward").contains(&"+Z".to_owned()));
    let s = apply_to(&mut j, &id, "orientation.a_zero_toward", "+X");
    assert!(
        s.warnings
            .iter()
            .all(|w| w.code != "setup.orientation.invalid"),
        "{:?}",
        s.warnings
    );
}

// --- Help beside each row (#24) --------------------------------------------

/// Rows of every Setup of `s` that have no help.
fn rows_without_help(s: &Snapshot) -> Vec<String> {
    s.project
        .setups
        .iter()
        .flat_map(|st| {
            vm(s, &st.id)
                .groups
                .into_iter()
                .flat_map(|g| g.rows)
                .filter(|r| r.help.as_deref().is_none_or(|h| h.len() < 20))
                .map(|r| format!("{}: {}", st.id, r.key))
                .collect::<Vec<_>>()
        })
        .collect()
}

#[test]
fn every_setup_row_has_help() {
    let mut missing = Vec::new();
    // 3-axis: margins, then a size, a point zero and a body stock.
    let mut j = opened("block");
    missing.extend(rows_without_help(j.snapshot.as_ref().unwrap()));
    for (key, text) in [
        ("stock.kind", "size"),
        ("zero.choice", "point"),
        ("scale.0", "2"),
    ] {
        missing.extend(rows_without_help(&apply(&mut j, key, text)));
    }
    missing.extend(rows_without_help(&apply(&mut j, "fixtures.add", "vise")));
    let mut j = opened("plate");
    missing.extend(rows_without_help(&apply(&mut j, "stock.kind", "body")));
    // Rotary with every fixture and a typed zero; indexed and based-on.
    let mut j = opened("shaft");
    for kind in ["chuck", "tailstock", "clamp", "vise"] {
        apply(&mut j, "fixtures.add", kind);
    }
    missing.extend(rows_without_help(&apply(&mut j, "zero.choice", "at")));
    missing.extend(rows_without_help(&apply(&mut j, "kind", "indexed")));
    let j = opened("flipside");
    missing.extend(rows_without_help(j.snapshot.as_ref().unwrap()));
    assert!(missing.is_empty(), "rows without help: {missing:#?}");
    // A length row says its unit.
    let j = opened("block");
    let v = vm(j.snapshot.as_ref().unwrap(), "s1");
    let h = v.row("stock.margin.0").unwrap().help.clone().unwrap();
    assert!(h.ends_with("Unit: mm."), "{h}");
}

// --- Inherited values (#29) ------------------------------------------------

/// The label of the entry a Choice row shows.
fn shown_label(v: &SetupVm, key: &str) -> String {
    let r = v.row(key).unwrap();
    match &r.widget {
        RowWidget::Choice(o) => o
            .iter()
            .find(|(x, _)| *x == r.value)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| panic!("{key}: {} not offered", r.value)),
        w => panic!("{w:?}"),
    }
}

#[test]
fn an_inherited_list_value_is_its_first_entry_and_choosing_it_resets() {
    let mut j = opened("flipside");
    let before = j.snapshot.clone().unwrap();
    let v = vm(&before, "s2");
    // Every inherited list shows "From Top (…)" as its value, first.
    for key in ["kind", "material", "work_offset", "zero.choice"] {
        let r = v.row(key).unwrap();
        assert_eq!(r.value, INHERIT, "{key}");
        assert!(r.origin.inherited, "{key}");
        let RowWidget::Choice(o) = &r.widget else {
            panic!()
        };
        assert_eq!(o[0].0, INHERIT, "{key}");
        assert!(shown_label(&v, key).starts_with("From Top ("), "{key}");
    }
    // Another entry overrides, in one undo step; the first entry still
    // says what the parent gives.
    let s = apply_to(&mut j, "s2", "work_offset", "G55");
    let v = vm(&s, "s2");
    let r = v.row("work_offset").unwrap();
    assert_eq!(r.value, "G55");
    assert!(!r.origin.inherited);
    let RowWidget::Choice(o) = &r.widget else {
        panic!()
    };
    assert_eq!(o[0], (INHERIT.to_owned(), "From Top (G54)".to_owned()));
    // Choosing it again resets.
    let s = apply_to(&mut j, "s2", "work_offset", INHERIT);
    assert_eq!(s.project.setup("s2").unwrap().work_offset, None);
    assert_eq!(vm(&s, "s2").row("work_offset").unwrap().value, INHERIT);
    undo(&mut j);
    let s = undo(&mut j);
    assert_eq!(s.project, before.project);
    // A root Setup has no inheritance.
    let v = vm(&before, "s1");
    let r = v.row("work_offset").unwrap();
    assert_eq!(r.origin, OriginVm::default());
    assert_eq!(r.value, "G54");
}

#[test]
fn the_rotary_rows_show_the_inheritance_with_the_parents_direction() {
    let mut j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    let v = vm(&s, "s2");
    for key in ["orientation.rotary_axis", "orientation.a_zero_toward"] {
        assert_eq!(v.row(key).unwrap().value, INHERIT, "{key}");
        assert!(v.row(key).unwrap().help.is_some(), "{key}");
    }
    let parent = vm(&s, "s1");
    let theirs = shown_label(&parent, "orientation.rotary_axis");
    assert_eq!(
        shown_label(&v, "orientation.rotary_axis"),
        format!("From Top ({theirs})")
    );
    // A = 0 of the child's own: both rows become local in one step, and
    // the inherited entry gives both back.
    let s = apply_to(&mut j, "s2", "orientation.a_zero_toward", "-Z");
    let v = vm(&s, "s2");
    assert_eq!(v.row("orientation.a_zero_toward").unwrap().value, "-Z");
    assert!(!v.row("orientation.rotary_axis").unwrap().origin.inherited);
    let s = apply_to(&mut j, "s2", "orientation.rotary_axis", INHERIT);
    assert!(s.project.setup("s2").unwrap().orientation.is_none());
}

#[test]
fn an_inherited_number_is_muted_and_a_local_one_can_take_the_parents_back() {
    let mut j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    // flipside's Bottom sets its own index angle.
    let r = vm(&s, "s2").row("index_angle").unwrap().clone();
    assert!(!r.origin.inherited);
    assert_eq!(r.origin.from.as_deref(), Some("Top"));
    assert_eq!(r.origin.reset, Some("index_angle"));
    // The clearance is the parent's: muted, from Top, no reset.
    let v = vm(&s, "s2");
    let r = v.row("clearance.radius").unwrap();
    assert!(r.origin.inherited);
    assert_eq!(r.origin.from.as_deref(), Some("Top"));
    assert_eq!(r.origin.reset, None);
    // A value of its own: the button takes the parent's back, one step.
    let s = apply_to(&mut j, "s2", "clearance.radius", "90");
    let r = vm(&s, "s2").row("clearance.radius").unwrap().clone();
    assert!(!r.origin.inherited);
    assert_eq!(r.origin.reset, Some("clearance"));
    j.edit(JobEdit::Model(reset_edit("s2", "clearance")));
    let s = j.wait_snapshot().unwrap();
    assert!(s.project.setup("s2").unwrap().clearance.is_none());
    // Rows under a list (the stock sizes) follow the list: muted, no button.
    let v = vm(&s, "s2");
    for r in v.groups.iter().flat_map(|g| &g.rows) {
        if r.key.starts_with("stock.") && r.key != "stock.kind" {
            assert_eq!(r.origin.reset, None, "{}", r.key);
        }
    }
}

#[test]
fn material_another_setup_left_is_a_stock_kind_named_after_it() {
    let mut j = opened("block");
    j.add_setup(SetupKind::ThreeAxis, Some("s1"));
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[1].id.clone();
    let v = vm(&s, &id);
    let r = v.row("stock.kind").unwrap();
    // The child's own stock is the material Top left: a kind, not the
    // inheritance, so its value is not the first entry.
    assert_eq!(r.value, "from_previous");
    assert_eq!(shown_label(&v, "stock.kind"), "Material left by Top");
    let RowWidget::Choice(o) = &r.widget else {
        panic!()
    };
    assert!(o[0].1.starts_with("From Top ("), "{o:?}");
    assert!(o.iter().filter(|(_, l)| l.contains("Top")).count() == 2);
    // Choosing the inheritance takes the parent's stock instead.
    let e = setup_edit(&s, &id, "stock.kind", INHERIT).unwrap();
    j.edit(JobEdit::Model(e));
    let s = j.wait_snapshot().unwrap();
    assert!(s.project.setup(&id).unwrap().stock.is_none());
    assert_eq!(vm(&s, &id).row("stock.kind").unwrap().value, INHERIT);
}

#[test]
fn taking_the_parents_kind_is_one_undo_step() {
    let mut j = opened("flipside");
    let before = j.snapshot.clone().unwrap();
    let s = apply_to(&mut j, "s2", "kind", "rotary");
    assert_eq!(vm(&s, "s2").row("kind").unwrap().value, "rotary");
    let s = apply_to(&mut j, "s2", "kind", INHERIT);
    assert_eq!(s.project.setup("s2").unwrap().kind, None);
    assert_eq!(vm(&s, "s2").row("kind").unwrap().value, INHERIT);
    undo(&mut j);
    let s = undo(&mut j);
    assert_eq!(s.project, before.project);
}

/// The Setup's inspector shows how its machine changes tools (#80), and
/// **Edit machine…** to change it.
#[test]
fn the_inspector_shows_the_machines_tool_change_style() {
    use fluut_model::machine::ToolChangeStyle;
    let j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    let info = |s: &Snapshot| {
        vm(s, &id)
            .info
            .into_iter()
            .find(|(k, _)| k == "Tool change")
            .map(|(_, v)| v)
    };
    assert_eq!(info(&s).as_deref(), Some("M6, automatic with a tool table"));
    let mut b = Snapshot::clone(&s);
    for m in &mut b.machines {
        m.tool_change = ToolChangeStyle::Pause;
    }
    assert_eq!(info(&b).as_deref(), Some("One file with pauses"));
    assert!(
        crate::vm::ribbon::RibbonVm::inspector_commands(crate::vm::ribbon::Target::Setup)
            .contains(&crate::vm::ribbon::Command::EditMachine)
    );
}
