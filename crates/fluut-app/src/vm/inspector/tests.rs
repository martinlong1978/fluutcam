// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::Jobs;
use crate::session::ToolpathStatus;
use crate::session::tests::opened;
use crate::session::tests::plans::{TWO, planned};
use crate::text::{Lang, set_lang};
use std::sync::Arc;

fn tp_vm(snap: &Snapshot, id: &str) -> ToolpathVm {
    match InspectorVm::new(
        Some(snap),
        &Selection::Toolpath(id.into()),
        "fluut/linuxcnc",
    ) {
        InspectorVm::Toolpath(t) => t,
        other => panic!("{other:?}"),
    }
}

fn field<'a>(vm: &'a ToolpathVm, path: &str) -> &'a FieldVm {
    vm.tabs
        .iter()
        .flat_map(|t| t.fields.iter())
        .find(|f| f.path == path)
        .unwrap_or_else(|| panic!("no field {path}"))
}

fn apply(j: &mut Jobs, e: Edit) -> Arc<Snapshot> {
    j.edit(e);
    j.wait_snapshot().unwrap()
}

#[test]
fn empty_and_setup() {
    assert!(matches!(
        InspectorVm::new(None, &Selection::None, "fluut/linuxcnc"),
        InspectorVm::Empty(_)
    ));
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let InspectorVm::Setup(vm) =
        InspectorVm::new(Some(&s), &Selection::Setup("s1".into()), "fluut/linuxcnc")
    else {
        panic!()
    };
    assert_eq!(vm.title, "Top");
    assert_eq!(vm.row("material").unwrap().value, "MDF");
}

#[test]
fn tabs_follow_the_groups() {
    let j = opened("block");
    let vm = tp_vm(j.snapshot.as_ref().unwrap(), "t1");
    let labels: Vec<&str> = vm.tabs.iter().map(|t| t.label.as_str()).collect();
    assert_eq!(labels, ["Tool", "Geometry", "Heights", "Passes", "Linking"]);
    assert_eq!(vm.title, "Pocket");
    assert_eq!(vm.subtitle, "pocket_2d · Top · 6 mm flat");
}

#[test]
fn visible_if_follows_the_pattern() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    // t1 uses the default pattern (offset); t2 is raster.
    let t1 = tp_vm(&s, "t1");
    assert!(field(&t1, "passes.offset_order").visible);
    assert!(!field(&t1, "passes.pass_angle_deg").visible);
    let t2 = tp_vm(&s, "t2");
    assert!(!field(&t2, "passes.offset_order").visible);
    assert!(field(&t2, "passes.pass_angle_deg").visible);
    assert_eq!(field(&t2, "passes.pass_angle_deg").value, "45");
    // Switching t1 to raster shows the angle.
    let s = apply(
        &mut j,
        value_edit("t1", "passes.pattern", Some(PValue::Enum("raster".into()))),
    );
    assert!(field(&tp_vm(&s, "t1"), "passes.pass_angle_deg").visible);
}

#[test]
fn values_defaults_and_units() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let vm = tp_vm(&s, "t1");
    let so = field(&vm, "passes.stepover");
    assert!(so.set);
    assert_eq!(so.value, "2.4");
    assert_eq!(so.widget, Widget::Number { unit: Some("mm") });
    assert_eq!(so.default_text, "Default: 2.4 mm (tool preset stepover)");
    // Feed comes from the MDF preset.
    let feed = field(&vm, "tool_params.feed.cut");
    assert!(!feed.set);
    assert_eq!(feed.value, "2000");
    assert_eq!(
        feed.widget,
        Widget::Number {
            unit: Some("mm/min")
        }
    );
    let dir = field(&vm, "passes.direction");
    assert_eq!(dir.value, "climb");
    assert!(matches!(&dir.widget, Widget::Enum { options } if options.len() == 2));
    let t2 = tp_vm(&s, "t2");
    let top = field(&t2, "heights.top");
    assert_eq!(top.value, "selection + 0.1 mm");
    assert!(matches!(
        &top.widget,
        Widget::Height { reference, offset, unit: Some("mm"), .. }
            if reference == "selection" && offset == "0.1"
    ));
    assert_eq!(field(&vm, "geometry.drive_faces").value, "1 selected");

    // In inches the same values show converted; entries are in inches.
    let mut inch = Snapshot::clone(&s);
    inch.project.units = DisplayUnit::Inch;
    let vm = tp_vm(&inch, "t1");
    assert_eq!(field(&vm, "passes.stepover").value, "0.0945");
    assert_eq!(
        field(&vm, "passes.stepover").widget,
        Widget::Number { unit: Some("in") }
    );
    let e = number_edit(&inch, "t1", "passes.stepover", "0.1").unwrap();
    assert_eq!(
        e,
        value_edit("t1", "passes.stepover", Some(PValue::Num(Num::float(2.54))))
    );
    // An explicit unit wins.
    let e = number_edit(&inch, "t1", "passes.stepover", "2mm").unwrap();
    assert_eq!(
        e,
        value_edit("t1", "passes.stepover", Some(PValue::Num(Num::float(2.0))))
    );
}

#[test]
fn a_roughing_stepover_says_that_it_is_from_the_preset() {
    let mut j = opened("rough3d");
    let ball = crate::jobs::Edit::Model(tool_edit("t2", "fluut/starter#ball-6"));
    let s = apply(&mut j, ball);
    let vm = tp_vm(&s, "t2");
    let so = field(&vm, "passes.stepover");
    assert!(!so.set);
    assert_eq!(so.value, "1.8");
    assert_eq!(so.default_text, "Default: 1.8 mm (tool preset, roughing)");
    assert!(so.diagnostics.is_empty(), "{:?}", so.diagnostics);
    // In inches it converts, and a typed value is stored in mm and wins.
    let mut inch = Snapshot::clone(&s);
    inch.project.units = DisplayUnit::Inch;
    let vm = tp_vm(&inch, "t2");
    assert_eq!(field(&vm, "passes.stepover").value, "0.0709");
    let e = number_edit(&inch, "t2", "passes.stepover", "0.05").unwrap();
    assert_eq!(
        e,
        value_edit("t2", "passes.stepover", Some(PValue::Num(Num::float(1.27))))
    );
    let s = apply(&mut j, e);
    assert_eq!(field(&tp_vm(&s, "t2"), "passes.stepover").value, "1.27");
    // A flat end mill without a roughing value keeps the general one.
    let flat = crate::jobs::Edit::Model(tool_edit("t1", "fluut/starter#flat-6"));
    let mut k = opened("block");
    let s = apply(&mut k, flat);
    let vm = tp_vm(&s, "t1");
    assert_eq!(
        field(&vm, "passes.stepover").default_text,
        "Default: 2.4 mm (tool preset stepover)"
    );
}

#[test]
fn entries() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let e = number_edit(&s, "t1", "passes.stepover", "tool.diameter*0.5").unwrap();
    assert_eq!(
        e,
        value_edit("t1", "passes.stepover", Some(PValue::Num(Num::float(3.0))))
    );
    // Empty entry clears the local value.
    let e = number_edit(&s, "t1", "passes.stepover", " ").unwrap();
    assert_eq!(e, value_edit("t1", "passes.stepover", None));
    // Counts are integers.
    let e = number_edit(&s, "t3", "passes.tabs.count", "6").unwrap();
    assert_eq!(
        e,
        value_edit("t3", "passes.tabs.count", Some(PValue::Num(Num::int(6))))
    );
    let err = number_edit(&s, "t1", "passes.stepover", "abc").unwrap_err();
    assert!(err.starts_with("Not a value: abc"), "{err}");
}

#[test]
fn validation_shows_under_its_field() {
    let mut j = opened("block");
    let e = number_edit(
        j.snapshot.as_ref().unwrap(),
        "t1",
        "passes.stepover",
        "tool.diameter+1",
    )
    .unwrap();
    let s = apply(&mut j, e);
    let vm = tp_vm(&s, "t1");
    let so = field(&vm, "passes.stepover");
    assert_eq!(so.value, "7");
    assert_eq!(so.diagnostics.len(), 1, "{:?}", so.diagnostics);
    assert_eq!(so.diagnostics[0].code, "param.passes.stepover.max");
    assert!(so.diagnostics[0].error);
    let passes = vm.tabs.iter().find(|t| t.group == Group::Passes).unwrap();
    assert_eq!(passes.errors, 1);
    // Other fields carry nothing.
    assert!(field(&vm, "passes.step_down").diagnostics.is_empty());
}

#[test]
fn pseudo_locale_reaches_every_label() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    set_lang(Lang::Pseudo);
    let vm = tp_vm(&s, "t3");
    set_lang(Lang::English);
    for t in &vm.tabs {
        assert!(t.label.starts_with('⟦'), "{}", t.label);
        for f in &t.fields {
            assert!(f.label.starts_with('⟦'), "{}", f.label);
            assert!(f.default_text.starts_with('⟦'), "{}", f.default_text);
        }
    }
}

#[test]
fn the_tool_dropdown_lists_the_libraries_and_writes_the_reference() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let vm = tp_vm(&s, "t1");
    let starter = "fluut/starter#ball-6";
    let (_, label) = vm
        .tool
        .options
        .iter()
        .find(|(r, _)| r == starter)
        .unwrap_or_else(|| panic!("{:?}", vm.tool.options));
    assert!(label.contains("Ball 6 mm"), "{label}");
    assert!(vm.tool.options.iter().any(|(r, _)| *r == vm.tool.value));
    assert!(vm.tool.diagnostics.is_empty());
    let e = crate::jobs::Edit::Model(tool_edit("t1", starter));
    let s = apply(&mut j, e);
    assert_eq!(s.project.toolpath("t1").unwrap().1.tool, starter);
    assert_eq!(tp_vm(&s, "t1").tool.value, starter);
    j.undo();
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert_ne!(s.project.toolpath("t1").unwrap().1.tool, starter);
}

#[test]
fn a_missing_tool_is_shown_and_reported_at_the_dropdown() {
    let mut j = opened("block");
    let e = crate::jobs::Edit::Model(tool_edit("t1", "nope#gone"));
    let s = apply(&mut j, e);
    let vm = tp_vm(&s, "t1");
    assert_eq!(vm.tool.value, "nope#gone");
    assert_eq!(vm.tool.options[0].0, "nope#gone");
    assert_eq!(vm.tool.diagnostics[0].code, "param.tool.missing");
    assert!(vm.general.iter().all(|d| d.code != "param.tool.missing"));
}

fn height_of(vm: &ToolpathVm, path: &str) -> (String, String) {
    match &field(vm, path).widget {
        Widget::Height {
            reference, offset, ..
        } => (reference.clone(), offset.clone()),
        w => panic!("{w:?}"),
    }
}

#[test]
fn a_height_edits_its_reference_and_offset_apart() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    // An unset height starts from its default.
    let vm = tp_vm(&s, "t1");
    assert_eq!(
        height_of(&vm, "heights.retract"),
        ("stock_top".to_owned(), "5".to_owned())
    );
    let e = height_edit(&s, "t1", "heights.retract", None, Some("7")).unwrap();
    let s = apply(&mut j, e);
    assert_eq!(
        height_of(&tp_vm(&s, "t1"), "heights.retract"),
        ("stock_top".to_owned(), "7".to_owned())
    );
    let e = height_edit(&s, "t1", "heights.retract", Some("model_top"), None).unwrap();
    let s = apply(&mut j, e);
    assert_eq!(
        height_of(&tp_vm(&s, "t1"), "heights.retract"),
        ("model_top".to_owned(), "7".to_owned())
    );
    assert!(field(&tp_vm(&s, "t1"), "heights.retract").set);
    assert!(height_edit(&s, "t1", "heights.retract", None, Some("high")).is_err());
    // Undo steps back through both.
    j.undo();
    j.wait();
    j.undo();
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert!(!field(&tp_vm(&s, "t1"), "heights.retract").set);
}

/// The words of a height that is tied to the model, and its offset.
fn tied_of(s: &Snapshot, path: &str) -> (Option<String>, String) {
    match &field(&tp_vm(s, "t1"), path).widget {
        Widget::Height {
            tied,
            offset,
            reference,
            ..
        } => {
            assert_eq!(tied.is_some(), reference.is_empty());
            (tied.clone(), offset.clone())
        }
        w => panic!("{w:?}"),
    }
}

/// A height that is tied to the model (D20 §4): the row says what to and
/// where, an edit of its offset or of another field keeps the pick, and a
/// reference from the list unties it.
#[test]
fn a_tied_height_is_shown_in_words_and_kept_by_edits() {
    const BOTTOM: &str = "heights.bottom";
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let (_, t) = s.project.toolpath("t1").unwrap();
    let floor = t.params.selections()[0].1.id().to_owned();
    let mut tie = |v: &str| {
        let e = ModelEdit::set_toolpath_field("t1", BOTTOM, Some(v));
        apply(&mut j, Edit::Model(e))
    };
    let edge = floor
        .replace("f-", "e-")
        .rsplit_once('.')
        .unwrap()
        .0
        .to_owned()
        + ".0";
    let corner = edge.replace("e-", "v-");
    for (key, id, word) in [
        ("edge", &edge, "Edge at Z "),
        ("vertex", &corner, "Corner at Z "),
    ] {
        let s = tie(&format!("{{ ref = {{ {key} = \"{id}\" }} }}"));
        let (words, _) = tied_of(&s, BOTTOM);
        assert!(words.as_ref().unwrap().starts_with(word), "{words:?}");
    }
    let s = tie(&format!(
        "{{ ref = {{ face = \"{floor}\" }}, offset = 0.5 }}"
    ));
    let (words, offset) = tied_of(&s, BOTTOM);
    let z = s.tied["t1"][BOTTOM];
    assert!(z < 0.0);
    assert_eq!(
        (words, &*offset),
        (Some(format!("Face at Z {z:.3}")), "0.5")
    );
    assert_eq!(
        field(&tp_vm(&s, "t1"), BOTTOM).value,
        format!("Face at Z {z:.3} + 0.5 mm")
    );
    let pick = |s: &Snapshot| {
        let (_, t) = s.project.toolpath("t1").unwrap();
        match t.params.get(BOTTOM) {
            Some(PValue::Height(h)) => h.pick().map(|p| p.id().to_owned()),
            _ => None,
        }
    };
    assert_eq!(pick(&s).as_ref(), Some(&floor));
    // Another offset, and another field.
    let e = height_edit(&s, "t1", BOTTOM, None, Some("-1")).unwrap();
    let s = apply(&mut j, e);
    assert!(s.edit_error.is_none(), "{:?}", s.edit_error);
    assert_eq!(pick(&s).as_ref(), Some(&floor));
    assert_eq!(tied_of(&s, BOTTOM).1, "-1");
    let e = number_edit(&s, "t1", "passes.stepover", "2").unwrap();
    let s = apply(&mut j, e);
    assert_eq!(pick(&s).as_ref(), Some(&floor));
    // In inches.
    let mut inch = Snapshot::clone(&s);
    inch.project.units = DisplayUnit::Inch;
    let words = format!("Face at Z {:.4}", z / 25.4);
    assert_eq!(tied_of(&inch, BOTTOM), (Some(words), "-0.0394".to_owned()));
    // A reference of the list unties it and keeps the offset.
    let e = height_edit(&s, "t1", BOTTOM, Some("model_bottom"), None).unwrap();
    let s = apply(&mut j, e);
    assert_eq!(pick(&s), None);
    assert_eq!(tied_of(&s, BOTTOM), (None, "-1".to_owned()));
    assert_eq!(height_of(&tp_vm(&s, "t1"), BOTTOM).0, "model_bottom");
    assert!(s.tied.is_empty());
    j.undo();
    let s = j.wait_snapshot().unwrap();
    assert_eq!(pick(&s), Some(floor));
}

/// The window says what is wrong with a tied height before anything is
/// calculated, and shows no height for it.
#[test]
fn a_tied_height_that_is_not_level_or_not_there_is_an_error_in_its_row() {
    const BOTTOM: &str = "heights.bottom";
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let scene = &s.scenes["s1"];
    let (_, t) = s.project.toolpath("t1").unwrap();
    let floor = t.params.selections()[0].1.id().to_owned();
    let stem = floor.rsplit_once('.').unwrap().0;
    let mut codes = Vec::new();
    for face in scene.faces.iter().chain([&format!("{stem}.999")]) {
        let v = format!("{{ ref = {{ face = \"{face}\" }} }}");
        let e = ModelEdit::set_toolpath_field("t1", BOTTOM, Some(&v));
        let s = apply(&mut j, Edit::Model(e));
        let found: Vec<&str> = (s.diagnostics["t1"].iter())
            .filter(|d| d.is_error() && d.field.as_deref() == Some(BOTTOM))
            .map(|d| &*d.code)
            .collect();
        let (words, _) = tied_of(&s, BOTTOM);
        if found.is_empty() {
            assert!(words.unwrap().starts_with("Face at Z "));
        } else {
            assert_eq!(words.as_deref(), Some("Face, height not known"));
            assert!(!s.tied.contains_key("t1"));
            let st = s.status["t1"];
            assert!(
                matches!(st, ToolpathStatus::Error | ToolpathStatus::Broken),
                "{st:?}"
            );
        }
        codes.extend(found.into_iter().map(str::to_owned));
    }
    for code in ["param.heights.pick.not_level", "model.pick.missing"] {
        assert!(codes.iter().any(|c| c == code), "{code}: {codes:?}");
    }
}

/// Bottom of a 3-D roughing toolpath without a value shows where it really
/// is: at the lowest picked face, or at the bottom of the model (#241).
#[test]
fn the_default_bottom_follows_the_picked_faces() {
    use fluut_model::ToolpathTypeId::{OptimisedLoad3d, Pocket3d};
    const BOTTOM: &str = "heights.bottom";
    const FACES: &str = "geometry.drive_faces";
    let pick = |sels: &[Sel]| Some(PValue::Selection(sels.to_vec()));
    let (face, body) = (Sel::Face("f-1.2".into()), Sel::Body("b-1".into()));
    for kind in [Pocket3d, OptimisedLoad3d] {
        let mut j = opened("block");
        j.add_toolpath("s1", kind);
        j.wait();
        let s = j.snapshot.clone().unwrap();
        let id = s.project.setups[0].toolpaths.last().unwrap().id.clone();
        let shown = |s: &Snapshot| {
            let vm = tp_vm(s, &id);
            let f = field(&vm, BOTTOM);
            assert!(!f.set);
            (height_of(&vm, BOTTOM).0, f.default_text.clone())
        };
        let whole = shown(&s);
        assert_eq!(whole.0, "model_bottom");
        let s = apply(
            &mut j,
            value_edit(&id, FACES, pick(std::slice::from_ref(&face))),
        );
        let picked = shown(&s);
        assert_eq!(picked.0, "selection");
        assert_ne!(picked.1, whole.1);
        // A new offset keeps the reference that is shown.
        assert_eq!(
            height_edit(&s, &id, BOTTOM, None, Some("1")).unwrap(),
            value_edit(
                &id,
                BOTTOM,
                Some(PValue::Height(HeightSpec::new("selection", 1.0)))
            )
        );
        // A whole body is no limit.
        let both = pick(&[face.clone(), body.clone()]);
        assert_eq!(shown(&apply(&mut j, value_edit(&id, FACES, both))), whole);
    }
}

#[test]
fn only_feed_offers_top_and_changing_its_offset_is_stored() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let vm = tp_vm(&s, "t1");
    let refs = |path: &str| match &field(&vm, path).widget {
        Widget::Height { refs, .. } => refs.iter().map(|r| r.0.clone()).collect::<Vec<_>>(),
        w => panic!("{w:?}"),
    };
    assert!(refs("heights.feed").contains(&"top".to_owned()));
    assert!(!refs("heights.retract").contains(&"top".to_owned()));
    let e = height_edit(&s, "t1", "heights.feed", None, Some("3")).unwrap();
    let s = apply(&mut j, e);
    assert!(s.edit_error.is_none(), "{:?}", s.edit_error);
    assert_eq!(
        height_of(&tp_vm(&s, "t1"), "heights.feed"),
        ("top".to_owned(), "3".to_owned())
    );
}

#[test]
fn heights_show_and_take_the_project_unit() {
    let j = opened("block");
    let mut inch = Snapshot::clone(j.snapshot.as_ref().unwrap());
    inch.project.units = DisplayUnit::Inch;
    let e = height_edit(&inch, "t1", "heights.retract", None, Some("1")).unwrap();
    assert_eq!(
        e,
        value_edit(
            "t1",
            "heights.retract",
            Some(PValue::Height(HeightSpec::new("stock_top", 25.4)))
        )
    );
}

#[test]
fn every_field_kind_of_every_type_has_an_editor() {
    use fluut_model::ToolpathTypeId;
    for t in ToolpathTypeId::ALL {
        for (path, m) in Params::leaf_fields(t) {
            let tp = Toolpath::new("x", "x", t, "");
            let cx = Cx {
                tp: &tp,
                tool: None,
                material: None,
                unit: DisplayUnit::Mm,
                on_sheet: false,
                tied: None,
                heights: None,
                rotary: false,
            };
            let w = cx.field(path.clone(), m).widget;
            assert_ne!(w, Widget::ReadOnly, "{t:?} {path}");
        }
    }
}

/// Every setting of every toolpath type has an (i) with its help (#24),
/// with the unit it is shown in.
#[test]
fn every_setting_of_every_type_has_help() {
    use fluut_model::ToolpathTypeId;
    let mut missing = Vec::new();
    for t in ToolpathTypeId::ALL {
        for (path, m) in Params::leaf_fields(t) {
            let tp = Toolpath::new("x", "x", t, "");
            let cx = Cx {
                tp: &tp,
                tool: None,
                material: None,
                unit: DisplayUnit::Inch,
                on_sheet: false,
                tied: None,
                heights: None,
                rotary: false,
            };
            match cx.field(path.clone(), m).help {
                Some(h) => assert!(!h.contains('`'), "{h}"),
                None => missing.push(format!("{}: {path}", t.as_str())),
            }
        }
    }
    assert!(
        missing.is_empty(),
        "no help in help.ftl for {} settings: {missing:#?}",
        missing.len()
    );
    // The unit follows the project's.
    let tp = Toolpath::new("x", "x", ToolpathTypeId::Pocket2d, "");
    let cx = Cx {
        tp: &tp,
        tool: None,
        material: None,
        unit: DisplayUnit::Inch,
        on_sheet: false,
        tied: None,
        heights: None,
        rotary: false,
    };
    let (path, m) = Params::leaf_fields(ToolpathTypeId::Pocket2d)
        .into_iter()
        .find(|(p, _)| p == "passes.stepover")
        .unwrap();
    let h = cx.field(path, m).help.unwrap();
    assert!(h.ends_with("Unit: in."), "{h}");
    // A type's own text wins over the shared one.
    let drill = crate::text::field_help_id("drill", "geometry.drive_faces");
    assert_eq!(drill, "help-drill-geometry-drive_faces");
    let contour = crate::text::field_help_id("contour_2d", "geometry.drive_faces");
    assert_eq!(contour, "help-geometry-drive_faces");
}

#[test]
fn points_and_text_are_entered_as_text() {
    let start = "passes.start_points";
    let mut j = opened("plate2d");
    j.add_toolpath("s1", fluut_model::ToolpathTypeId::Contour2d);
    j.wait();
    let s2 = j.snapshot.clone().unwrap();
    let id = s2.project.setups[0].toolpaths.last().unwrap().id.clone();
    assert!(points_edit(&s2, &id, "passes.tabs.points", "1 2").is_err());
    assert!(points_edit(&s2, &id, "passes.tabs.points", "a b c").is_err());
    let e = points_edit(&s2, &id, "passes.tabs.points", "1 2 3; 4 5 6").unwrap();
    assert_eq!(
        e,
        value_edit(
            &id,
            "passes.tabs.points",
            Some(PValue::Points(vec![
                [Num::float(1.0), Num::float(2.0), Num::float(3.0)],
                [Num::float(4.0), Num::float(5.0), Num::float(6.0)]
            ]))
        )
    );
    assert_eq!(
        points_edit(&s2, &id, start, "").unwrap(),
        value_edit(&id, start, None)
    );
    // A field of one point takes no second one.
    j.add_toolpath("s1", fluut_model::ToolpathTypeId::Spiral);
    j.wait();
    let s3 = j.snapshot.clone().unwrap();
    let id = s3.project.setups[0].toolpaths.last().unwrap().id.clone();
    assert!(points_edit(&s3, &id, "passes.centre", "1 2 3").is_ok());
    assert!(points_edit(&s3, &id, "passes.centre", "1 2 3; 4 5 6").is_err());
}

/// The inspector shows the preset of the material a Setup inherits (#113):
/// "Bottom" of the flipside project sets none itself.
#[test]
fn an_inherited_material_gives_the_inspector_its_preset() {
    let j = opened("flipside");
    let s = j.snapshot.clone().unwrap();
    assert_eq!(s.project.setup("s2").unwrap().material, None);
    let f = tp_vm(&s, "t3");
    assert_eq!(field(&f, "passes.stepover").value, "2.4");
}

fn texts(d: &[DiagVm]) -> Vec<&str> {
    d.iter().map(|d| &*d.code).collect()
}

/// A list of tools stands in the place of the one tool (#144): each with the
/// presets of its own, or what is typed for it.
#[test]
fn a_list_of_tools_shows_each_with_its_values() {
    let two = "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\", stepover = 1.5 }]";
    let j = planned(two);
    let s = j.snapshot.clone().unwrap();
    let vm = tp_vm(&s, "t1");
    let list = vm.tools.as_ref().expect("a list");
    assert_eq!(list.summary, "2 tools");
    assert_eq!(vm.subtitle, "pocket_2d · Top · 2 tools");
    let [one, two] = &list.entries[..] else {
        panic!("{list:?}");
    };
    assert_eq!((&*one.label, &*two.label), ("Tool 1", "Tool 2"));
    // The same picker as for one tool.
    let single = tp_vm(&s, "t2").tool;
    assert_eq!(two.tool.options, single.options);
    assert_eq!(two.tool.value, "shop#flat-6");
    assert_eq!(one.tool.value, "fluut/starter#flat-12");
    let named: Vec<&str> = two.values.iter().map(|f| &*f.label).collect();
    assert_eq!(
        named,
        ["Spindle speed", "Cut feed", "Step down", "Stepover"]
    );
    assert_eq!(two.values[3].path, "passes.tools.1.stepover");
    // A typed value, and the preset that it has the place of.
    assert_eq!((&*two.values[3].value, two.values[3].set), ("1.5", true));
    let preset = s.tools.get("shop#flat-6").unwrap();
    let material = s.project.setup("s1").unwrap().material.clone();
    let preset = preset.preset(material.as_deref()).unwrap();
    let default = format!(
        "Default: {} mm (tool preset stepover)",
        fmt_num(preset.get("stepover").unwrap())
    );
    assert_eq!(two.values[3].default_text, default);
    let first = &one.values[3];
    assert!(!first.set && !first.value.is_empty());
    for f in one.values.iter().chain(&two.values) {
        assert!(f.help.is_some(), "{}", f.path);
        assert!(matches!(f.widget, Widget::Number { .. }));
    }
    let moves = |e: &ToolEntryVm| (e.can_move_up, e.can_move_down);
    assert_eq!((moves(one), moves(two)), ((false, true), (true, false)));
    // The values of one tool are not shown beside a list.
    for path in [
        "tool_params.spindle_rpm",
        "tool_params.feed.cut",
        "tool_params.feed.plunge",
        "passes.stepover",
        "passes.step_down",
        "passes.tools",
    ] {
        assert!(!field(&vm, path).visible, "{path}");
    }
    assert!(field(&vm, "tool_params.coolant").visible);
    assert!(field(&vm, "passes.wall_allowance").visible);
    // One tool shows as before.
    let vm = tp_vm(&s, "t2");
    assert_eq!(vm.tools, None);
    assert!(field(&vm, "passes.stepover").visible);
}

/// State and time of each tool are in the list, and the time of all.
#[test]
fn the_tools_of_a_list_have_their_state_and_time() {
    let mut j = planned(TWO);
    j.calculate(crate::jobs::CalcTargets::All);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let list = tp_vm(&s, "t1").tools.unwrap();
    let clock = |id: &str| crate::vm::playback::clock(s.times[id]);
    assert_eq!(list.summary, format!("2 tools, {}", clock("t1")));
    for (e, id) in list.entries.iter().zip(["t1~1", "t1~2"]) {
        let part = e.part.as_ref().unwrap();
        assert_eq!((&*part.id, &*part.time), (id, &*clock(id)));
    }
}

/// What is wrong with a value of one tool stands at that value.
#[test]
fn a_message_about_a_tool_of_a_list_is_at_that_tool() {
    let bad = "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\", stepover = 9.0 }]";
    let mut j = planned(bad);
    let vm = tp_vm(&j.snapshot.clone().unwrap(), "t1");
    let list = vm.tools.as_ref().unwrap();
    assert!(list.diagnostics.is_empty());
    assert!(
        list.entries[0]
            .values
            .iter()
            .all(|f| f.diagnostics.is_empty())
    );
    let d = texts(&list.entries[1].values[3].diagnostics);
    assert_eq!(d, ["param.passes.stepover.max"]);
    // The tab with the list counts it, and no other.
    let errors: Vec<usize> = vm.tabs.iter().map(|t| t.errors).collect();
    assert_eq!(errors, [1, 0, 0, 0, 0]);
    assert!(vm.general.is_empty(), "{:?}", vm.general);

    // The wrong order is said at the tool that is too large.
    let set = |v: &str, key: &str| Edit::Model(ModelEdit::set_toolpath_field("t1", key, Some(v)));
    let turned = "[{ tool = \"shop#flat-6\" }, { tool = \"fluut/starter#flat-12\" }]";
    let vm = tp_vm(&apply(&mut j, set(turned, "passes.tools")), "t1");
    let list = vm.tools.as_ref().unwrap();
    assert!(texts(&list.entries[0].tool.diagnostics).is_empty());
    assert_eq!(
        texts(&list.entries[1].tool.diagnostics),
        ["param.tools.order"]
    );

    // A list with an error has no parts, and is still shown to be mended. A
    // field that is wrong beside it is shown with its message.
    let s = apply(&mut j, set("3.0", "passes.stepover"));
    let vm = tp_vm(&s, "t1");
    let f = field(&vm, "passes.stepover");
    assert!(f.visible && f.set);
    assert_eq!(texts(&f.diagnostics), ["param.tools.value"]);
    let list = vm.tools.as_ref().unwrap();
    assert_eq!(list.entries.len(), 2);
    assert!(list.entries.iter().all(|e| e.part.is_none()));
    let s = apply(&mut j, set("\"shop#flat-6\"", "tool"));
    let list = tp_vm(&s, "t1").tools.unwrap();
    assert_eq!(texts(&list.diagnostics), ["param.tools.single"]);
}

/// A message of one tool that is not about its values names the tool.
#[test]
fn other_messages_of_one_tool_name_it() {
    let mut j = planned(TWO);
    let e = ModelEdit::set_toolpath_field("t1", "passes.wall_allowance", Some("4.0"));
    let s = apply(&mut j, Edit::Model(e));
    let vm = tp_vm(&s, "t1");
    let f = field(&vm, "passes.wall_allowance");
    assert_eq!(f.diagnostics.len(), 1, "{:?}", f.diagnostics);
    assert!(f.diagnostics[0].text.starts_with("6 mm flat: "), "{f:?}");
}

/// An expression in the box of a tool is for that tool.
#[test]
fn a_value_of_a_tool_is_typed_like_any_other() {
    use crate::vm::tool_list::{ToolAct, typed};
    let j = planned(TWO);
    let s = j.snapshot.clone().unwrap();
    let value = |at, key, v| ToolAct::Value { at, key, value: v };
    let num = |v| Some(PValue::Num(Num::float(v)));
    assert_eq!(
        typed(&s, "t1", 0, "stepover", " tool.diameter*0.25 "),
        Ok(value(0, "stepover", num(3.0)))
    );
    assert_eq!(
        typed(&s, "t1", 1, "stepover", "tool.diameter*0.25"),
        Ok(value(1, "stepover", num(1.5)))
    );
    assert_eq!(typed(&s, "t1", 1, "feed", " "), Ok(value(1, "feed", None)));
    let why = typed(&s, "t1", 1, "feed", "fast").unwrap_err();
    assert!(why.starts_with("Not a value: fast"), "{why}");
}

/// The top of a pocket is where it starts, and is called so (D19 §4.3).
#[test]
fn a_pocket_has_a_start_depth() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let top = |id: &str| {
        let vm = tp_vm(&s, id);
        let f = field(&vm, "heights.top");
        (f.label.clone(), f.help.clone().unwrap())
    };
    let (label, help) = top("t1");
    assert_eq!(label, "Start depth");
    assert!(help.contains("earlier toolpath"), "{help}");
    assert_eq!(top("t3").0, "Top");
}

/// The project `vcarve`, its V-carving with these values set.
fn carved(values: &[(&str, &str)]) -> (Jobs, std::sync::Arc<Snapshot>) {
    let mut j = opened("vcarve");
    let mut s = j.snapshot.clone().unwrap();
    for (key, v) in values {
        let e = ModelEdit::set_toolpath_field("t1", key, Some(v));
        s = apply(&mut j, Edit::Model(e));
        assert_eq!(s.edit_error, None, "{key}");
    }
    (j, s)
}

const FLAT: &str = "[{ tool = \"fluut/starter#flat-12\" }, { tool = \"fluut/starter#flat-6\" }]";

/// The tools for the flat areas are a list beside the V tool, which keeps its
/// picker and its values (#146).
#[test]
fn the_tools_for_flat_areas_are_beside_the_v_tool() {
    let (mut j, s) = carved(&[("passes.flat_tools", FLAT)]);
    let vm = tp_vm(&s, "t1");
    assert_eq!(vm.tool.value, "shop#v-90");
    let list = vm.tools.as_ref().expect("a list");
    assert!(list.beside);
    assert_eq!(list.summary, "Tools for the flat areas: 2");
    assert_eq!(vm.subtitle, "engrave · Top · 3 tools");
    let labels: Vec<&str> = list.entries.iter().map(|e| &*e.label).collect();
    assert_eq!(labels, ["Tool 1", "Tool 2"]);
    let ids: Vec<&str> = (list.entries.iter())
        .map(|e| &*e.part.as_ref().unwrap().id)
        .collect();
    assert_eq!(ids, ["t1~1", "t1~2"]);
    let two = &list.entries[1];
    assert_eq!(two.values[3].path, "passes.flat_tools.1.stepover");
    for f in &two.values {
        assert!(f.help.is_some(), "{}", f.path);
    }
    // The values of the V tool.
    for path in [
        "tool_params.spindle_rpm",
        "tool_params.feed.cut",
        "passes.stepover",
        "passes.step_down",
    ] {
        assert!(field(&vm, path).visible, "{path}");
    }
    assert!(!field(&vm, "passes.flat_tools").visible);

    // A message is at the tool that it is about, also one of the V tool.
    let bad = "[{ tool = \"fluut/starter#flat-6\", stepover = 9.0 }]";
    let set = |key: &str, v: &str| Edit::Model(ModelEdit::set_toolpath_field("t1", key, Some(v)));
    apply(&mut j, set("passes.flat_tools", bad));
    let vm = tp_vm(&apply(&mut j, set("passes.stepover", "50.0")), "t1");
    let list = vm.tools.as_ref().unwrap();
    let at_entry = texts(&list.entries[0].values[3].diagnostics);
    assert_eq!(at_entry, ["param.passes.stepover.max"]);
    let own = texts(&field(&vm, "passes.stepover").diagnostics);
    assert_eq!(own, ["param.engrave.stepover.max"]);
    // The V tool is not one of the list.
    let vm = tp_vm(
        &apply(&mut j, set("tool", "\"fluut/starter#flat-6\"")),
        "t1",
    );
    assert!(!texts(&vm.tool.diagnostics).is_empty(), "{:?}", vm.general);
    let list = vm.tools.as_ref().unwrap();
    assert!(texts(&list.entries[0].tool.diagnostics).is_empty());
}

/// The inspector shows the height of the ridges that the V tool leaves on a
/// flat area: half the stepover, less the flat tip, by the slope of its side.
#[test]
fn the_stepover_of_a_v_tool_shows_its_ridges() {
    let (mut j, s) = carved(&[("passes.stepover", "0.6")]);
    let note = |s: &Snapshot| field(&tp_vm(s, "t1"), "passes.stepover").note.clone();
    // 90 degrees with a tip of 0.2 mm: (0.6 - 0.2) / 2.
    let want = "Ridges on a flat area: up to 0.2 mm high, and higher in its corners.";
    assert_eq!(note(&s).as_deref(), Some(want));
    let e = Edit::Model(ModelEdit::set_toolpath_field("t1", "passes.stepover", None));
    let s = apply(&mut j, e);
    let shown = note(&s).unwrap();
    assert!(shown.contains("0.0") || shown.contains("0.1 mm"), "{shown}");
    // Not for a tool that has no slope, nor for another field.
    let vm = tp_vm(&s, "t1");
    assert_eq!(field(&vm, "passes.step_down").note, None);
    let j = opened("block");
    let vm = tp_vm(&j.snapshot.clone().unwrap(), "t1");
    assert_eq!(field(&vm, "passes.stepover").note, None);
}

/// Settings without an effect are not shown, unless a message is about them.
#[test]
fn a_v_carving_shows_the_settings_it_uses() {
    let shows = |s: &Snapshot, path: &str| field(&tp_vm(s, "t1"), path).visible;
    let (mut j, s) = carved(&[]);
    assert!(shows(&s, "passes.stepover") && shows(&s, "geometry.border.curves"));
    let set = |key: &str, v: &str| Edit::Model(ModelEdit::set_toolpath_field("t1", key, Some(v)));
    let s = apply(&mut j, set("passes.clear_flat", "false"));
    assert!(!shows(&s, "passes.stepover"));
    apply(&mut j, set("passes.line_depth", "0.5"));
    let s = apply(&mut j, set("passes.lines", "\"all\""));
    for path in [
        "passes.max_depth",
        "passes.clear_flat",
        "passes.stepover",
        "passes.corner_sharpening",
        "geometry.border.curves",
        "geometry.border.distance",
    ] {
        assert!(!shows(&s, path), "{path}");
    }
    assert!(shows(&s, "passes.line_depth") && shows(&s, "passes.line_width"));
}
