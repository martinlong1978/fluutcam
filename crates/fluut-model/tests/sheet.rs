// SPDX-License-Identifier: MIT OR Apache-2.0

//! The Setup kind `sheet` in the project file (D19 §3.2, #136): reading and
//! writing, what it refuses, inheritance, and toolpaths without a depth.

use fluut_model::document::Document;
use fluut_model::edit::Edit;
use fluut_model::params::{PValue, ToolpathTypeId};
use fluut_model::project::{
    Corner, Project, SetupKind, SheetAt, SheetZ, Toolpath, ZeroSpec, read, write,
};
use fluut_model::setup::{FieldOrigin, resolve_setup};
use fluut_model::sheet;
use fluut_model::tools::{ToolLibrary, ToolStore};
use fluut_model::validate::{ValidateCx, validate};
use fluut_model::{Diagnostic, Num};
use proptest::prelude::*;

const HEAD: &str =
    "name    = \"P\"\nunits   = \"mm\"\nmachine = \"fluut/generic-3axis-router@1\"\n";

const SHEET: &str = r#"
[[setup]]
id          = "s1"
name        = "Front"
kind        = "sheet"
material    = "Birch plywood"
work_offset = "G54"
sheet       = { width = 600, length = 400, thickness = 12 }
zero        = { method = "sheet", at = "front_left", z = "top" }
cut_through = 0.3
clearance   = { kind = "plane", offset = 10 }
fixtures    = []
"#;

fn file(minor: &str, setups: &str) -> String {
    format!("format  = \"fluut.project/1{minor}\"\n{HEAD}{setups}")
}

fn project(setups: &str) -> Project {
    let l = read(&file(".5", setups)).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

fn refused(setups: &str) -> String {
    read(&file(".5", setups)).unwrap_err().0
}

/// A Setup `s1` with these lines.
fn sheet_with(lines: &str) -> String {
    format!(
        "\n[[setup]]\nid = \"s1\"\nkind = \"sheet\"\n\
         sheet = {{ width = 600, length = 400, thickness = 12 }}\n{lines}\n"
    )
}

fn codes(d: &[Diagnostic]) -> Vec<&str> {
    d.iter().map(|d| d.code.as_str()).collect()
}

#[test]
fn a_sheet_reads_and_writes_as_it_is() {
    let text = file(".5", SHEET);
    let p = project(SHEET);
    assert_eq!(write(&p), text);
    let r = resolve_setup(&p, "s1").unwrap();
    assert_eq!(codes(&r.diagnostics), Vec::<&str>::new());
    assert_eq!(r.kind, SetupKind::Sheet);
    assert!(!r.kind.is_rotary());
    assert_eq!(r.sheet.unwrap().mm(), Some([600.0, 400.0, 12.0]));
    assert_eq!(r.cut_through.v, 0.3);
    assert_eq!(r.stock, None);
}

#[test]
fn every_zero_reads_and_writes() {
    for at in SheetAt::ALL {
        for z in SheetZ::ALL {
            let zero = format!(
                "zero = {{ method = \"sheet\", at = \"{}\", z = \"{}\" }}",
                at.as_str(),
                z.as_str()
            );
            let p = project(&sheet_with(&zero));
            assert_eq!(p.setups[0].zero, Some(ZeroSpec::Sheet { at, z }));
            assert_eq!(read(&write(&p)).unwrap().project, p);
        }
    }
}

#[test]
fn what_is_left_out_is_safe() {
    let p = project(&sheet_with(""));
    let r = resolve_setup(&p, "s1").unwrap();
    assert_eq!(
        r.cut_through,
        Num::int(0),
        "nothing may be cut below the sheet"
    );
    assert_eq!(
        r.zero,
        ZeroSpec::Sheet {
            at: SheetAt::Corner(Corner::FrontLeft),
            z: SheetZ::Top
        }
    );
    assert_eq!(r.clearance.unwrap().plane_offset(), Some(10.0));
    assert_eq!(codes(&r.diagnostics), Vec::<&str>::new());
}

#[test]
fn only_a_project_with_a_sheet_has_the_new_version() {
    assert!(write(&project(SHEET)).starts_with("format  = \"fluut.project/1.5\""));
    let p = project("\n[[setup]]\nid = \"s1\"\nkind = \"three_axis\"\n");
    assert!(write(&p).starts_with("format  = \"fluut.project/1\"\n"));
}

#[test]
fn a_file_with_a_mistake_is_refused_with_the_field() {
    for (lines, want) in [
        (
            "geometry = { bodies = [\"b-1\"] }",
            "`setup[0].geometry` cannot be used in a Sheet",
        ),
        (
            "orientation = { tool_axis = \"+Z\", x_axis = \"+X\" }",
            "`setup[0].orientation` cannot be used in a Sheet",
        ),
        (
            "index_angle = { mode = \"absolute\", value = 0 }",
            "`setup[0].index_angle` cannot be used in a Sheet",
        ),
        (
            "stock = { kind = \"block\" }",
            "`setup[0].stock` cannot be used in a Sheet",
        ),
        (
            "cut_through = -0.1",
            "`setup[0].cut_through` must be 0 or more",
        ),
        (
            "cut_through = \"deep\"",
            "`setup[0].cut_through`: expected a number",
        ),
        (
            "cut_through = inf",
            "`setup[0].cut_through`: expected a number",
        ),
        (
            "zero = { method = \"sheet\", at = \"middle\" }",
            "`setup[0].zero.at`: `middle` is not one of back_left, back, back_right, left, \
             centre, right, front_left, front, front_right",
        ),
        (
            "zero = { method = \"sheet\", z = \"bottom\" }",
            "`setup[0].zero.z`: `bottom` is not one of top, table",
        ),
        // A Setup has it no more (#210, #136).
        (
            "region = { floor_z = -5 }",
            "`setup[0].region` is not a Setup field any more",
        ),
    ] {
        let e = refused(&sheet_with(lines));
        assert!(e.starts_with(want), "{lines}: {e}");
    }
    let size = |z: &str| format!("\n[[setup]]\nid = \"s1\"\nkind = \"sheet\"\nsheet = {z}\n");
    for (z, want) in [
        (
            "{ width = 0, length = 4, thickness = 1 }",
            "`setup[0].sheet.width` must be above 0",
        ),
        (
            "{ width = 1, length = -4, thickness = 1 }",
            "`setup[0].sheet.length` must be above 0",
        ),
        (
            "{ width = 1, length = 4, thickness = nan }",
            "`setup[0].sheet.thickness`: expected a number",
        ),
    ] {
        assert_eq!(refused(&size(z)), want);
    }
}

#[test]
fn a_region_is_refused_in_every_kind() {
    for kind in ["three_axis", "rotary", "indexed"] {
        let e = refused(&format!(
            "\n[[setup]]\nid = \"s1\"\nkind = \"{kind}\"\nregion = {{ floor_z = -5 }}\n"
        ));
        assert!(e.contains("Remove the line"), "{e}");
        assert!(e.contains("cut_through"), "{e}");
    }
}

#[test]
fn a_sheet_without_a_size_is_an_error() {
    let p = project("\n[[setup]]\nid = \"s1\"\nkind = \"sheet\"\n");
    let r = resolve_setup(&p, "s1").unwrap();
    assert_eq!(codes(&r.diagnostics), ["setup.sheet.size"]);
    // The user types one size after the other: what is there is kept, and
    // the message names what is not.
    for (size, missing) in [
        ("{ }", "width, length, thickness"),
        ("{ width = 600 }", "length, thickness"),
        ("{ width = 600, thickness = 12 }", "length"),
    ] {
        let p = project(&format!(
            "\n[[setup]]\nid = \"s1\"\nkind = \"sheet\"\nsheet = {size}\n"
        ));
        assert_eq!(read(&write(&p)).unwrap().project, p, "{size}");
        let r = resolve_setup(&p, "s1").unwrap();
        assert_eq!(r.sheet.unwrap().mm(), None);
        assert_eq!(codes(&r.diagnostics), ["setup.sheet.size"]);
        let want = format!("Give its {missing}, above 0");
        let said = &r.diagnostics[0].message;
        assert!(said.contains(&want), "{said}");
    }
}

#[test]
fn a_sheet_and_another_kind_do_not_mix() {
    let of = |text: &str, id: &str| {
        let p = project(text);
        let r = resolve_setup(&p, id).unwrap();
        codes(&r.diagnostics)
            .iter()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
    };
    let child = |more: &str| format!("\n[[setup]]\nid = \"s2\"\nbased_on = \"s1\"\n{more}\n");
    let flat = "\n[[setup]]\nid = \"s1\"\nkind = \"three_axis\"\n";
    // Of another kind, on a Sheet and the other way round.
    let on_sheet = of(&format!("{SHEET}{}", child("kind = \"three_axis\"")), "s2");
    assert!(
        on_sheet.contains(&"setup.based_on.sheet".into()),
        "{on_sheet:?}"
    );
    let on_flat = of(&format!("{flat}{}", child("kind = \"sheet\"")), "s2");
    assert!(
        on_flat.contains(&"setup.based_on.sheet".into()),
        "{on_flat:?}"
    );
    // The kind may be inherited: the reader cannot see it.
    let stock = of(
        &format!("{SHEET}{}", child("stock = { kind = \"from_previous\" }")),
        "s2",
    );
    assert_eq!(stock, ["setup.sheet.key"]);
    // The zero of the other.
    let zero = of(
        &sheet_with("zero = { method = \"stock_top_centre\" }"),
        "s1",
    );
    assert_eq!(zero, ["setup.zero.kind"]);
    let zero = of(&format!("{flat}zero = {{ method = \"sheet\" }}\n"), "s1");
    assert_eq!(zero, ["setup.zero.kind"]);
    let round = of(
        &sheet_with("clearance = { kind = \"cylinder\", radius = 5 }"),
        "s1",
    );
    assert_eq!(round, ["setup.sheet.clearance"]);
    let through = of(&format!("{flat}cut_through = 1\n"), "s1");
    assert_eq!(through, ["setup.sheet.only"]);
    let size = "sheet = { width = 1, length = 1, thickness = 1 }\n";
    assert_eq!(of(&format!("{flat}{size}"), "s1"), ["setup.sheet.only"]);
}

#[test]
fn a_sheet_based_on_a_sheet_inherits() {
    let p = project(&format!(
        "{SHEET}\n[[setup]]\nid = \"s2\"\nbased_on = \"s1\"\n\
         zero = {{ method = \"sheet\", at = \"centre\", z = \"table\" }}\n"
    ));
    let (a, b) = (
        resolve_setup(&p, "s1").unwrap(),
        resolve_setup(&p, "s2").unwrap(),
    );
    assert_eq!(codes(&b.diagnostics), Vec::<&str>::new());
    assert_eq!(
        (b.kind, b.sheet, b.cut_through),
        (SetupKind::Sheet, a.sheet, a.cut_through)
    );
    assert_eq!(b.origin("sheet"), &FieldOrigin::Inherited("s1".into()));
    assert_eq!(
        b.origin("cut_through"),
        &FieldOrigin::Inherited("s1".into())
    );
    assert_eq!(b.origin("zero"), &FieldOrigin::Local);
}

#[test]
fn edits_undo_and_never_leave_a_file_that_does_not_open() {
    let mut d = Document::new(project(SHEET));
    let start = d.project().clone();
    let set = |k: &str, v: &str| Edit::set_setup_field("s1", k, Some(v));
    let good = [
        set("sheet", "{ width = 300, length = 200, thickness = 18.5 }"),
        set(
            "zero",
            "{ method = \"sheet\", at = \"centre\", z = \"table\" }",
        ),
        set("cut_through", "0"),
        Edit::set_setup_field("s1", "cut_through", None),
    ];
    for e in good.clone() {
        d.apply(e).unwrap();
        assert_eq!(read(&write(d.project())).unwrap().project, *d.project());
    }
    for _ in &good {
        assert!(d.undo().is_some());
    }
    assert_eq!(*d.project(), start);
    for bad in [
        set("stock", "{ kind = \"block\" }"),
        set("orientation", "{ tool_axis = \"+Z\", x_axis = \"+X\" }"),
        set("cut_through", "-1"),
        set("sheet", "{ width = 1, length = 1, thickness = 0 }"),
        set(
            "sheet",
            "{ width = 1, length = 1, thickness = 1, depth = 2 }",
        ),
        set("region", "{ floor_z = 1 }"),
    ] {
        assert!(d.apply(bad.clone()).is_err(), "{bad:?}");
        assert_eq!(*d.project(), start);
    }
}

const TOOLS: &str = r#"
format = "fluut.tools/1"
id = "t"
[[tool]]
id = "flat"
shape = "flat"
diameter = 6
flute_length = 40
[[tool.preset]]
material = "m"
rpm = 10000
feed = 1000
plunge = 300
stepover = 2
step_down = 2
optimal_load = 1
[[tool]]
id = "vee"
shape = "v"
diameter = 12
half_angle_deg = 30
tip_diameter = 0
flute_length = 40
[[tool.preset]]
material = "m"
rpm = 10000
feed = 1000
plunge = 300
"#;

fn tools() -> ToolStore {
    let mut tools = ToolStore::new();
    tools.insert(ToolLibrary::parse(TOOLS).unwrap().0);
    tools
}

fn check(t: &Toolpath, kind: SetupKind, tools: &ToolStore) -> Vec<Diagnostic> {
    let cx = ValidateCx {
        material: Some("m"),
        setup_kind: kind,
        ..ValidateCx::new(tools.get(&t.tool))
    };
    validate(t, &cx)
}

#[test]
fn a_new_toolpath_on_a_sheet_needs_a_depth_and_says_where() {
    use ToolpathTypeId as T;
    let tools = tools();
    for kind in T::ALL {
        let tool = if matches!(kind, T::Engrave | T::Chamfer2d) {
            "t#vee"
        } else {
            "t#flat"
        };
        let mut t = Toolpath::new("t1", "", kind, tool);
        let of = |t: &Toolpath, setup| -> Vec<(String, String)> {
            check(t, setup, &tools)
                .iter()
                .filter(|d| d.code.starts_with("param.sheet.") || d.code.starts_with("param.type."))
                .map(|d| (d.code.clone(), d.field.clone().unwrap_or_default()))
                .collect()
        };
        let here = of(&t, SetupKind::Sheet);
        if !kind.allowed_setups().contains(&SetupKind::Sheet) {
            assert_eq!(here, [("param.type.sheet".into(), "type".into())], "{kind}");
            continue;
        }
        let Some(field) = sheet::depth_field(&t.params) else {
            assert_eq!(kind, T::ManualNc);
            assert_eq!(here, [], "{kind}");
            continue;
        };
        assert_eq!(here, [("param.sheet.depth".into(), field.into())], "{kind}");
        // The other kinds keep their defaults.
        assert_eq!(of(&t, SetupKind::ThreeAxis), [], "{kind}");
        // Cutting out is the only new toolpath with a depth.
        let mut new = t.clone();
        sheet::new_toolpath(&mut new, SetupKind::Sheet);
        assert_eq!(new != t, kind == T::Contour2d, "{kind}");
        // With its sides chosen from how the curves lie in each other.
        assert_eq!(new.params.is_set("passes.side"), kind == T::Contour2d);
        let mut flat = t.clone();
        sheet::new_toolpath(&mut flat, SetupKind::ThreeAxis);
        assert_eq!(flat, t, "{kind}");
        // With a depth there is nothing to say.
        let depth = if field == "heights.bottom" {
            PValue::Height(fluut_model::params::HeightSpec::new("stock_top", -3.0))
        } else {
            PValue::Num(Num::int(1))
        };
        t.params.set(field, Some(depth)).unwrap();
        assert_eq!(of(&t, SetupKind::Sheet), [], "{kind}");
    }
}

#[test]
fn a_trace_that_follows_the_curve_needs_its_own_depth() {
    let mut t = Toolpath::new("t1", "", ToolpathTypeId::Trace, "t#flat");
    t.params
        .set("passes.depth_mode", Some(PValue::Enum("curve".into())))
        .unwrap();
    assert_eq!(sheet::missing_depth(&t.params), Some("passes.curve_depth"));
}

#[test]
fn heights_of_a_model_are_refused_on_a_sheet() {
    let tools = tools();
    let mut t = Toolpath::new("t1", "", ToolpathTypeId::Pocket2d, "t#flat");
    for r in ["model_top", "model_bottom", "work_zero", "stock_top"] {
        for f in ["heights.bottom", "heights.top", "heights.clearance"] {
            let mut t = t.clone();
            let h = |r| {
                Some(PValue::Height(fluut_model::params::HeightSpec::new(
                    r, -1.0,
                )))
            };
            t.params.set("heights.bottom", h("stock_top")).unwrap();
            t.params.set(f, h(r)).unwrap();
            let bad = |k| -> Vec<Option<String>> {
                check(&t, k, &tools)
                    .into_iter()
                    .filter(|d| d.code == "param.heights.reference.sheet")
                    .map(|d| d.field)
                    .collect()
            };
            let want = if r == "stock_top" {
                vec![]
            } else {
                vec![Some(f.to_owned())]
            };
            assert_eq!(bad(SetupKind::Sheet), want, "{r} in {f}");
            assert_eq!(bad(SetupKind::ThreeAxis), [], "{r} in {f}");
        }
    }
    // Nor can a height there be tied to a model.
    for f in ["clearance", "retract", "feed", "top", "bottom"].map(|f| format!("heights.{f}")) {
        let mut t = t.clone();
        for (f, h) in [
            (
                "heights.bottom",
                fluut_model::params::HeightSpec::new("stock_top", -1.0),
            ),
            (
                &*f,
                fluut_model::params::HeightSpec::tied(
                    fluut_model::params::Sel::Edge("e-0.1".into()),
                    0.0,
                ),
            ),
        ] {
            t.params.set(f, Some(PValue::Height(h))).unwrap();
        }
        let d = check(&t, SetupKind::Sheet, &tools);
        let d = d.iter().find(|d| d.code == "param.heights.reference.sheet");
        let d = d.unwrap_or_else(|| panic!("{f}"));
        assert!(d.is_error() && d.field.as_deref() == Some(&*f), "{d:?}");
        assert!(d.message.contains("cannot be tied"), "{}", d.message);
    }
    // A face has the model top as its default bottom: one error, for the depth.
    t = Toolpath::new("t1", "", ToolpathTypeId::Face, "t#flat");
    let all = check(&t, SetupKind::Sheet, &tools);
    assert_eq!(
        codes(&all).iter().filter(|c| c.contains("heights")).count(),
        0,
        "{all:?}"
    );
}

fn sizes() -> impl Strategy<Value = (f64, f64, f64, f64, usize, usize)> {
    (
        1e-3..5e3,
        1e-3..5e3,
        1e-3..200.0,
        0.0..50.0,
        0usize..9,
        0usize..2,
    )
}

proptest! {
    #[test]
    fn any_sheet_comes_back_as_it_was((w, l, t, c, at, z) in sizes()) {
        let text = format!(
            "\n[[setup]]\nid = \"s1\"\nkind = \"sheet\"\n\
             sheet = {{ width = {w:?}, length = {l:?}, thickness = {t:?} }}\n\
             zero = {{ method = \"sheet\", at = \"{}\", z = \"{}\" }}\ncut_through = {c:?}\n",
            SheetAt::ALL[at].as_str(), SheetZ::ALL[z].as_str()
        );
        let p = project(&text);
        prop_assert_eq!(&read(&write(&p)).unwrap().project, &p);
        // What the hash of a result is made of holds all of it.
        let r = resolve_setup(&p, "s1").unwrap();
        prop_assert_eq!(codes(&r.diagnostics), Vec::<&str>::new());
        let mut q = p.clone();
        q.setups = vec![std::sync::Arc::new(r.to_setup())];
        let back = read(&write(&q)).unwrap().project;
        let b = resolve_setup(&back, "s1").unwrap();
        prop_assert_eq!((b.sheet, b.cut_through, b.zero), (r.sheet, r.cut_through, r.zero));
    }
}
