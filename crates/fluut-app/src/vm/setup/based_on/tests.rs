// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::{Edit as JobEdit, Jobs};
use crate::session::tests::opened;
use crate::vm::Selection;
use crate::vm::inspector::InspectorVm;
use crate::vm::setup::{RowWidget, SetupVm, setup_edit};
use fluut_model::project::SetupKind;
use std::sync::Arc;

fn vm(s: &Snapshot, id: &str) -> SetupVm {
    match InspectorVm::new(Some(s), &Selection::Setup(id.into()), "fluut/linuxcnc") {
        InspectorVm::Setup(v) => v,
        other => panic!("{other:?}"),
    }
}

fn snap(j: &Jobs) -> Arc<Snapshot> {
    j.snapshot.clone().unwrap()
}

fn resolved(s: &Snapshot, id: &str) -> fluut_model::setup::ResolvedSetup {
    resolve_setup(&s.project, id).unwrap()
}

fn apply(j: &mut Jobs, e: Edit) -> Arc<Snapshot> {
    j.edit(JobEdit::Model(e));
    j.wait_snapshot().unwrap()
}

#[test]
fn the_kinds_of_a_child_keep_the_class_of_kind() {
    use SetupKind as K;
    assert_eq!(child_kinds(K::ThreeAxis), [K::ThreeAxis]);
    assert_eq!(child_kinds(K::Rotary), [K::Rotary, K::Indexed]);
    assert_eq!(child_kinds(K::Indexed), [K::Rotary, K::Indexed]);
    assert_eq!(child_kinds(K::Sheet), [K::Sheet]);
}

#[test]
fn parents_are_the_earlier_setups_of_the_same_class() {
    let mut j = opened("flipside");
    let s = snap(&j);
    assert!(parents(&s, "s1").is_empty());
    assert_eq!(parents(&s, "s2"), [("s1".to_owned(), "Top".to_owned())]);
    // A 3-axis Setup after them can be based on neither.
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    let s = snap(&j);
    let id = s.project.setups[2].id.clone();
    assert!(parents(&s, &id).is_empty());
    // A rotary one can be based on either.
    j.add_setup(SetupKind::Rotary, None);
    j.wait();
    let s = snap(&j);
    let id = s.project.setups[3].id.clone();
    let ids: Vec<String> = parents(&s, &id).into_iter().map(|(i, _)| i).collect();
    assert_eq!(ids, ["s1", "s2"]);
}

#[test]
fn the_based_on_row_is_first_and_lists_none_and_the_parents() {
    let j = opened("flipside");
    let s = snap(&j);
    let v = vm(&s, "s2");
    let first = &v.groups[0].rows[0];
    assert_eq!(first.key, "based_on");
    assert_eq!(first.label, "Based on");
    assert_eq!(first.value, "s1");
    assert!(first.help.is_some());
    let RowWidget::Choice(o) = &first.widget else {
        panic!("{first:?}")
    };
    assert_eq!(
        o,
        &[
            (String::new(), "None".to_owned()),
            ("s1".to_owned(), "Top".to_owned())
        ]
    );
    // It is not itself inherited: it names the parent.
    assert!(!first.origin.inherited && first.origin.from.is_none());
    let top = vm(&s, "s1");
    let row = top.row("based_on").unwrap();
    assert_eq!(row.value, "");
    assert_eq!(
        row.widget,
        RowWidget::Choice(vec![(String::new(), "None".to_owned())])
    );
}

#[test]
fn detaching_copies_the_inherited_values_in_one_step() {
    let mut j = opened("flipside");
    let before = snap(&j);
    let r0 = resolved(&before, "s2");
    let e = setup_edit(&before, "s2", "based_on", "").unwrap();
    let after = apply(&mut j, e);
    let st = after.project.setup("s2").unwrap();
    assert_eq!(st.based_on, None);
    let r1 = resolved(&after, "s2");
    // Nothing the Setup resolves to changes; the material the parent left
    // becomes that stock.
    assert_eq!(r1.to_setup(), r0.to_setup());
    assert_eq!(r1.stock, before.project.setup("s1").unwrap().stock);
    for f in fluut_model::setup::INHERITED_FIELDS {
        assert!(
            !matches!(r1.origin(f), FieldOrigin::Inherited(_)),
            "{f}: {:?}",
            r1.origin(f)
        );
    }
    assert!(
        r1.diagnostics.iter().all(|d| !d.is_error()),
        "{:?}",
        r1.diagnostics
    );
    // One undo step brings the parent back.
    j.undo();
    j.wait();
    assert_eq!(snap(&j).project, before.project);
}

#[test]
fn basing_on_a_parent_inherits_the_equal_values_and_keeps_the_rest() {
    let mut j = opened("flipside");
    let s = snap(&j);
    let s = apply(&mut j, base_on_edit(&s, "s2", None).unwrap());
    let r0 = resolved(&s, "s2");
    let e = base_on_edit(&s, "s2", Some("s1")).unwrap();
    let s = apply(&mut j, e);
    let st = s.project.setup("s2").unwrap();
    assert_eq!(st.based_on.as_deref(), Some("s1"));
    // What equals Top's is inherited again; the angle (180, not 0) stays.
    assert_eq!(st.kind, None);
    assert_eq!(st.orientation, None);
    assert_eq!(st.zero, None);
    assert_eq!(st.stock, None);
    assert!(st.index_angle.is_some());
    let r1 = resolved(&s, "s2");
    assert_eq!(r1.to_setup(), r0.to_setup());
    assert_eq!(r1.origin("index_angle"), &FieldOrigin::Local);
    // Undo is one step: detached again.
    j.undo();
    j.wait();
    assert_eq!(snap(&j).project.setup("s2").unwrap().based_on, None);
}

#[test]
fn a_new_root_setup_based_on_another_keeps_what_differs() {
    let mut j = opened("shaft");
    j.add_setup(SetupKind::Indexed, None);
    j.wait();
    let s = snap(&j);
    let id = s.project.setups[1].id.clone();
    let r0 = resolved(&s, &id);
    let s = apply(&mut j, base_on_edit(&s, &id, Some("s1")).unwrap());
    let st = s.project.setup(&id).unwrap();
    // The material and the zero are Turn's; the kind and stock are not,
    // so they stay the Setup's own.
    assert_eq!(st.material, None);
    assert_eq!(st.zero, None);
    assert_eq!(st.kind, Some(SetupKind::Indexed));
    assert!(st.stock.is_some());
    assert_eq!(resolved(&s, &id).to_setup(), r0.to_setup());
}

#[test]
fn choosing_the_parent_in_the_row_bases_the_setup_on_it() {
    let mut j = opened("flipside");
    let s = snap(&j);
    let s = apply(&mut j, setup_edit(&s, "s2", "based_on", "").unwrap());
    assert_eq!(vm(&s, "s2").row("based_on").unwrap().value, "");
    let s = apply(&mut j, setup_edit(&s, "s2", "based_on", "s1").unwrap());
    assert_eq!(vm(&s, "s2").row("based_on").unwrap().value, "s1");
}

#[test]
fn a_parent_of_the_other_class_or_later_is_refused() {
    let mut j = opened("flipside");
    j.add_setup(SetupKind::ThreeAxis, None);
    j.wait();
    let s = snap(&j);
    let id = s.project.setups[2].id.clone();
    assert!(base_on_edit(&s, &id, Some("s1")).is_err());
    assert!(base_on_edit(&s, "s1", Some("s2")).is_err());
    assert!(base_on_edit(&s, "s1", Some("s1")).is_err());
}

/// A Sheet that is based on another keeps what it is: above all the depth
/// that a tool may go into the table, also when its own is the default 0.
#[test]
fn basing_a_sheet_on_another_keeps_its_size_zero_and_depth() {
    let mut j = opened("sheet");
    j.add_setup(SetupKind::Sheet, None);
    j.wait();
    let mut s = snap(&j);
    let id = s.project.setups[1].id.clone();
    for (key, value) in [
        ("sheet.width", "50"),
        ("sheet.length", "80"),
        ("sheet.thickness", "3"),
        ("zero.z", "table"),
    ] {
        s = apply(&mut j, setup_edit(&s, &id, key, value).unwrap());
    }
    let what = |s: &Snapshot| {
        let r = resolved(s, &id);
        (r.sheet.unwrap().mm(), r.zero.clone(), r.cut_through.v)
    };
    let before = what(&s);
    assert_eq!((before.0, before.2), (Some([50.0, 80.0, 3.0]), 0.0));
    assert_eq!(resolved(&s, "s1").cut_through.v, 0.2);
    let s = apply(&mut j, base_on_edit(&s, &id, Some("s1")).unwrap());
    assert_eq!(what(&s), before);
    assert_eq!(resolved(&s, &id).based_on.as_deref(), Some("s1"));
    let s = apply(&mut j, base_on_edit(&s, &id, None).unwrap());
    assert_eq!(what(&s), before);
}
