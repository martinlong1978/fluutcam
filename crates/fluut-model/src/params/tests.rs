// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

fn load(kind: ToolpathTypeId, src: &str) -> Result<(Params, Vec<String>), String> {
    let t: toml::Table = toml::from_str(src).map_err(|e| e.to_string())?;
    let mut w = Vec::new();
    Params::from_toml(kind, &t, &mut w).map(|p| (p, w))
}

fn contour(src: &str) -> Result<(Params, Vec<String>), String> {
    load(ToolpathTypeId::Contour2d, src)
}

#[test]
fn every_kind_parses() {
    let (p, w) = contour(
        r#"
        [tool_params]
        spindle_rpm = 18000
        feed = { cut = 2000.5, plunge = 600 }
        coolant = "mist"
        [geometry]
        drive_curves = [{ body = "b-1" }, { edge = "e-2" }, { face = "f-3" }]
        [heights]
        bottom = { ref = "stock_bottom", offset = -0.2 }
        [passes]
        depth_count = 3
        finish_every_level = true
        start_points = [[1, 2.5, -3]]
        tabs = { mode = "points", points = [[0, 0, 0], [1.5, 2, 3]], ramp_angle_deg = 30 }
        "#,
    )
    .unwrap();
    assert!(w.is_empty());
    assert_eq!(
        p.get("tool_params.spindle_rpm"),
        Some(&PValue::Num(Num::int(18000)))
    );
    assert_eq!(
        p.get("tool_params.feed.cut"),
        Some(&PValue::Num(Num::float(2000.5)))
    );
    assert_eq!(
        p.get("geometry.drive_curves"),
        Some(&PValue::Selection(vec![
            Sel::Body("b-1".into()),
            Sel::Edge("e-2".into()),
            Sel::Face("f-3".into())
        ]))
    );
    assert_eq!(
        p.get("heights.bottom"),
        Some(&PValue::Height(HeightSpec::new("stock_bottom", -0.2)))
    );
    assert_eq!(
        p.get("passes.finish_every_level"),
        Some(&PValue::Bool(true))
    );
    assert!(matches!(p.get("passes.tabs.points"), Some(PValue::Points(v)) if v.len() == 2));
    assert_eq!(p.get("passes.side"), None);
}

#[test]
fn wrong_kinds_are_load_errors() {
    for (src, want) in [
        ("[passes]\nstep_down = \"4\"", "expected a number"),
        ("[passes]\ndepth_count = 2.0", "expected an integer"),
        ("[passes]\nfinish_every_level = 1", "expected true or false"),
        ("[passes]\nside = \"middle\"", "is not one of"),
        (
            "[heights]\ntop = { ref = \"top\" }",
            "is not a height reference",
        ),
        (
            "[heights]\ntop = { ref = \"stock_top\", z = 1 }",
            "unknown key `z`",
        ),
        (
            "[geometry]\ndrive_curves = [{ solid = \"x\" }]",
            "is not body, face or edge",
        ),
        (
            "[geometry]\ndrive_curves = [{ body = 1 }]",
            "ids are strings",
        ),
        ("[passes]\nstart_points = [[1, 2]]", "expected a point"),
        ("[passes]\ntabs = 3", "expected an inline table"),
        ("[passes]\nstep_down = nan", "finite"),
        ("passes = 3", "must be a table"),
    ] {
        let e = contour(src).unwrap_err();
        assert!(e.contains(want), "{src}: {e}");
    }
}

#[test]
fn unknown_keys() {
    // Passes: error.
    let e = contour("[passes]\nstepp_down = 1").unwrap_err();
    assert!(e.contains("unknown key `passes.stepp_down`"), "{e}");
    // In an inline table of passes: error.
    let e = contour("[passes]\ntabs = { mode = \"off\", size = 2 }").unwrap_err();
    assert!(e.contains("unknown key `passes.tabs.size`"), "{e}");
    // Other groups: warning, value dropped.
    let (p, w) = contour("[linking]\nretrakt = \"full\"").unwrap();
    assert_eq!(w, ["unknown key `linking.retrakt` ignored"]);
    assert!(p.group(Group::Linking).is_empty());
    // A common field the type does not declare: error (spec 03 §3.10.3).
    let e = contour("[geometry]\nboundary = { side = \"inside\" }").unwrap_err();
    assert!(e.contains("not used by this toolpath type"), "{e}");
    let e = load(
        ToolpathTypeId::Parallel,
        "[linking]\nramp = { kind = \"helix\" }",
    )
    .unwrap_err();
    assert!(e.contains("not used"), "{e}");
    // Ramp kinds are per type.
    assert!(contour("[linking]\nramp = { kind = \"helix\" }").is_err());
    assert!(
        load(
            ToolpathTypeId::Pocket2d,
            "[linking]\nramp = { kind = \"helix\" }"
        )
        .is_ok()
    );
}

#[test]
fn numbers_keep_their_form() {
    let (p, _) =
        contour("[passes]\nstep_down = 4.0\nstock_to_leave = 0\nmachining_tolerance = 1e-5")
            .unwrap();
    let mut out = String::new();
    p.write(&mut out, "");
    assert_eq!(
        out,
        "\n[setup.toolpath.passes]\nmachining_tolerance = 1e-5\nstep_down           = 4.0\nstock_to_leave      = 0\n"
    );
}

#[test]
fn set_keeps_canonical_order_and_checks_kind() {
    let mut p = Params::new(ToolpathTypeId::Pocket2d);
    p.set("passes.stock_to_leave", Some(PValue::Num(Num::float(0.2))))
        .unwrap();
    p.set("passes.pattern", Some(PValue::Enum("raster".into())))
        .unwrap();
    p.set("linking.ramp.angle_deg", Some(PValue::Num(Num::int(5))))
        .unwrap();
    let keys: Vec<_> = p.group(Group::Passes).iter().map(|(k, _)| k).collect();
    assert_eq!(keys, ["pattern", "stock_to_leave"]);
    assert!(
        p.set("passes.pattern", Some(PValue::Enum("spiral".into())))
            .is_err()
    );
    assert!(
        p.set("passes.side", Some(PValue::Enum("inside".into())))
            .is_err()
    );
    assert!(p.set("passes.stepover", Some(PValue::Bool(true))).is_err());
    p.set("linking.ramp.angle_deg", None).unwrap();
    assert!(p.group(Group::Linking).is_empty());
}

#[test]
fn class_text_lists_every_leaf() {
    let p = Params::new(ToolpathTypeId::Contour2d);
    let r = p.class_text(Class::R);
    assert!(r.contains("passes.tabs.width = -"));
    assert!(!r.contains("tool_params"));
    let pp = p.class_text(Class::P);
    assert!(pp.contains("tool_params.feed.transition = -"));
    assert!(!pp.contains("passes"));
}

#[test]
fn metadata_lookup() {
    let m = Params::meta(ToolpathTypeId::Contour2d, "linking.lead_in.radius").unwrap();
    assert_eq!(m.class, Class::R);
    assert_eq!(m.label_id(), "param-radius-label");
    assert!(Params::meta(ToolpathTypeId::Contour2d, "geometry.boundary").is_none());
    assert_eq!(
        Params::meta(ToolpathTypeId::Parallel, "heights.top")
            .unwrap()
            .default,
        DefaultRule::Const(ConstVal::Height("model_top", 0.0))
    );
}

/// The 3-D roughing types go down to the lowest picked face, unless a whole
/// body is picked or nothing is (#241). Other types keep their default.
#[test]
fn the_default_bottom_of_roughing_follows_the_picked_faces() {
    let bottom = |p: &Params| match p.default_of("heights.bottom") {
        Some(DefaultRule::Const(ConstVal::Height(r, _))) => r,
        d => panic!("{d:?}"),
    };
    for t in [
        ToolpathTypeId::Pocket3d,
        ToolpathTypeId::OptimisedLoad3d,
        ToolpathTypeId::Parallel,
    ] {
        let rough = t != ToolpathTypeId::Parallel;
        let mut p = Params::new(t);
        assert!(!p.limited_to_faces());
        assert_eq!(bottom(&p), "model_bottom");
        let mut pick = |s: &[Sel]| {
            let v = Some(PValue::Selection(s.to_vec()));
            p.set("geometry.drive_faces", v).unwrap();
            (p.limited_to_faces(), bottom(&p))
        };
        let (face, body) = (Sel::Face("f-1.2".into()), Sel::Body("b-1".into()));
        let faces = pick(std::slice::from_ref(&face));
        assert_eq!(
            faces,
            (rough, if rough { "selection" } else { "model_bottom" })
        );
        assert_eq!(pick(&[face, body]), (false, "model_bottom"));
        assert_eq!(pick(&[]), (false, "model_bottom"));
    }
}

#[test]
fn only_the_feed_height_may_refer_to_top() {
    let mut p = Params::new(ToolpathTypeId::Pocket2d);
    let top = || Some(PValue::Height(HeightSpec::new("top", 3.0)));
    assert!(p.set("heights.feed", top()).is_ok());
    assert!(p.set("heights.retract", top()).is_err());
    let v: toml::Value = toml::from_str("v = { ref = \"top\", offset = 3.0 }")
        .map(|t: toml::Table| t["v"].clone())
        .unwrap();
    assert!(p.set_toml("heights.feed", Some(&v)).is_ok());
    assert!(p.set_toml("heights.clearance", Some(&v)).is_err());
}

fn pocket(heights: &str) -> Result<(Params, Vec<String>), String> {
    load(ToolpathTypeId::Pocket2d, heights)
}

#[test]
fn a_height_may_be_tied_to_a_face_an_edge_or_a_corner() {
    let src = "\n  [setup.toolpath.heights]\n  \
               clearance = { ref = \"stock_top\", offset = 8 }\n  \
               top       = { ref = { face = \"f-0.3\", name = \"F2:top\" } }\n  \
               bottom    = { ref = { vertex = \"v-0.17\" }, offset = 1.5 }\n";
    let file = src.replace("setup.toolpath.", "");
    let (p, w) = pocket(&file).unwrap();
    assert!(w.is_empty(), "{w:?}");
    assert_eq!(
        p.get("heights.bottom"),
        Some(&PValue::Height(HeightSpec::tied(
            Sel::Vertex("v-0.17".into()),
            1.5
        )))
    );
    assert_eq!(
        p.selections(),
        [
            ("heights.top".into(), Sel::Face("f-0.3".into())),
            ("heights.bottom".into(), Sel::Vertex("v-0.17".into())),
        ]
    );
    assert_eq!(p.pick_name("f-0.3"), Some("F2:top"));
    // As it was read, so it is written.
    let mut out = String::new();
    p.write(&mut out, "  ");
    assert_eq!(out, src);
    // The hash has the pick in it, without the name.
    assert!(
        p.class_text(Class::R)
            .contains("heights.top = { ref = { face = \"f-0.3\" } }\n")
    );
    // An edit carries the name, and a new offset keeps the pick.
    let mut q = Params::new(ToolpathTypeId::Pocket2d);
    let t = p.field_toml("heights.top").unwrap();
    let v: toml::Table = toml::from_str(&format!("v = {t}")).unwrap();
    q.set_toml("heights.top", Some(&v["v"])).unwrap();
    assert_eq!(q.field_toml("heights.top"), Some(t));
    // Back to a name: nothing is left of the pick.
    q.set(
        "heights.top",
        Some(PValue::Height(HeightSpec::new("stock_top", 0.0))),
    )
    .unwrap();
    assert!(q.selections().is_empty());
    assert!(!q.has_pick_names());
}

#[test]
fn a_tied_height_of_another_form_is_a_load_error() {
    for (r, want) in [
        ("{}", "a tied height has"),
        ("{ body = \"b-1\" }", "a tied height has"),
        ("{ artwork = \"a1\" }", "a tied height has"),
        ("{ face = \"f-1\", edge = \"e-1\" }", "a tied height has"),
        ("{ face = \"f-1\", offset = 2 }", "a tied height has"),
        ("{ face = 3 }", "ids are strings"),
        ("{ face = \"f-1\", name = 3 }", "`name` is a string"),
        ("{ face = \"e-1\" }", "`e-1` is no face"),
        ("{ vertex = \"f-1\" }", "`f-1` is no vertex"),
        ("{ edge = \"a1/e-1\" }", "is no edge"),
        ("{ point = \"p\" }", "a tied height has"),
        ("[\"f-1\"]", "a height needs `ref`"),
        ("\"f-1\"", "is not a height reference"),
    ] {
        let e = pocket(&format!("[heights]\ntop = {{ ref = {r} }}")).unwrap_err();
        assert!(e.contains(want), "{r}: {e}");
    }
    // Nothing else is tied to a corner, and an X position to nothing.
    let e = pocket("[geometry]\ndrive_faces = [{ vertex = \"v-1\" }]").unwrap_err();
    assert!(e.contains("only a height"), "{e}");
    let rotary = ToolpathTypeId::RotaryAlongX;
    let e = load(rotary, "[geometry]\nx_start = { ref = { face = \"f-1\" } }").unwrap_err();
    assert!(e.contains("an X position is not tied"), "{e}");
    let tied = |s: Sel| Some(PValue::Height(HeightSpec::tied(s, 0.0)));
    let mut p = Params::new(rotary);
    assert!(
        p.set("geometry.x_start", tied(Sel::Face("f-1".into())))
            .is_err()
    );
    assert!(p.set("heights.top", tied(Sel::Body("b-1".into()))).is_err());
    let corner = Some(PValue::Selection(vec![Sel::Vertex("v-1".into())]));
    assert!(p.set("geometry.drive_faces", corner).is_err());
}

/// Every height of every type is in the list of picks, and gets the new id
/// when a model update moves it: a height that is left out here would keep
/// a number that means another face.
#[test]
fn every_height_of_every_type_takes_part_in_picks() {
    for kind in ToolpathTypeId::ALL {
        for (path, m) in Params::leaf_fields(kind) {
            if m.kind != FieldKind::Height {
                continue;
            }
            let mut p = Params::new(kind);
            let t: toml::Table =
                toml::from_str("v = { ref = { edge = \"e-0.4\", name = \"N\" }, offset = 2 }")
                    .unwrap();
            p.set_toml(&path, Some(&t["v"])).unwrap();
            let held = Sel::Edge("e-0.4".into());
            assert_eq!(p.selections(), [(path.clone(), held)], "{kind} {path}");
            p.move_selections(&|f, id| {
                assert_eq!((f, id), (path.as_str(), "e-0.4"));
                Some("e-0.9".into())
            });
            assert_eq!(
                p.field_toml(&path).as_deref(),
                Some("{ ref = { edge = \"e-0.9\", name = \"N\" }, offset = 2 }")
            );
            let picks = crate::picks::params_picks("t1", &p);
            assert_eq!(picks.len(), 1);
            assert_eq!((&*picks[0].field, &*picks[0].id), (&*path, "e-0.9"));
        }
    }
}
