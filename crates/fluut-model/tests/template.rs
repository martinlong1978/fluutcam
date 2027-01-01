// SPDX-License-Identifier: MIT OR Apache-2.0

//! Templates (D06 §4.4): resolution, expressions, application.

use fluut_model::defs::DefRef;
use fluut_model::document::Document;
use fluut_model::library::{DefKind, LayerKind, Library};
use fluut_model::params::{Num, PValue};
use fluut_model::project::{Project, Setup, SetupKind, StockSpec, read, write};
use fluut_model::setup::resolve_setup;
use fluut_model::template::Target;
use fluut_model::tools::{ToolLibrary, ToolStore};
use std::sync::Arc;

const TOOLS: &str = r#"format = "fluut.tools/1"
id = "shop"
[[tool]]
id = "flat-6"
shape = "flat"
diameter = 6
flute_length = 20
[[tool]]
id = "flat-10"
shape = "flat"
diameter = 10
"#;

/// The D06 §4.4 form, with an M3 type.
const BASE: &str = r#"format  = "fluut.template/1"
id      = "fluut/pocket-default"
version = "1.0"
kind    = "toolpath"
[toolpath]
type = "pocket_2d"
name = "Pocket"
[toolpath.passes]
stepover  = "0.4*tool.diameter"
step_down = 3
[toolpath.linking]
ramp = { kind = "helix", angle_deg = 3, radius = "tool.radius - 0.5" }
"#;

const MDF: &str = r#"format  = "fluut.template/1"
id      = "user/mdf-pocket"
version = "1.0"
kind    = "toolpath"
extends = "fluut/pocket-default@1"
[toolpath.passes]
step_down      = "tool.flute_length / 4"
stock_to_leave = 0.2
"#;

const SETUP: &str = r#"format  = "fluut.template/1"
id      = "user/sheet"
version = "1.0"
kind    = "setup"
[setup]
kind     = "three_axis"
material = "MDF"
stock    = { kind = "block", margin = [5, 5, 0] }
[[toolpath]]
template = "user/mdf-pocket@1"
name     = "Pockets"
[[toolpath]]
type = "contour_2d"
name = "Cut out"
tool = "shop#flat-10"
[toolpath.passes]
step_down = "tool.diameter / 2"
"#;

fn setup() -> (Library, ToolStore) {
    let mut l = Library::new();
    l.add(DefKind::Template, LayerKind::BuiltIn, "base", BASE)
        .unwrap();
    l.add(DefKind::Template, LayerKind::User, "mdf", MDF)
        .unwrap();
    l.add(DefKind::Template, LayerKind::User, "sheet", SETUP)
        .unwrap();
    let mut tools = ToolStore::new();
    tools.insert(ToolLibrary::parse(TOOLS).unwrap().0);
    (l, tools)
}

fn r(s: &str) -> DefRef {
    DefRef::parse(s).unwrap()
}

fn project() -> Project {
    let mut p = Project::new("T", "fluut/generic-3axis-router@1");
    p.setups.push(Arc::new(Setup::new("s1", "Top")));
    p
}

fn num(p: &Project, tp: &str, path: &str) -> f64 {
    p.toolpath(tp)
        .unwrap()
        .1
        .params
        .get(path)
        .unwrap()
        .num()
        .unwrap()
}

#[test]
fn toolpath_template_with_extends_and_expressions() {
    let (l, tools) = setup();
    let t = l.template(&r("user/mdf-pocket@1")).unwrap();
    assert_eq!(t.layer, "user/mdf-pocket@1.0");
    let target = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t1".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    let e = l
        .apply_template(
            &r("user/mdf-pocket@1"),
            &target,
            &tools,
            &mut || unreachable!(),
        )
        .unwrap();
    let mut d = Document::new(project());
    d.apply(e).unwrap();
    let p = d.project();
    let (_, tp) = p.toolpath("t1").unwrap();
    assert_eq!(tp.name, "Pocket");
    assert_eq!(tp.template.as_deref(), Some("user/mdf-pocket@1.0"));
    assert_eq!(num(p, "t1", "passes.stepover"), 0.4 * 6.0);
    // The child overrides the parent's step-down, evaluated for this tool.
    assert_eq!(num(p, "t1", "passes.step_down"), 5.0);
    assert_eq!(num(p, "t1", "passes.stock_to_leave"), 0.2);
    assert_eq!(num(p, "t1", "linking.ramp.radius"), 2.5);
    // The file holds numbers only (D15 §1.6).
    let text = write(p);
    assert!(!text.contains("tool."), "{text}");
    assert!(
        text.contains("template = \"user/mdf-pocket@1.0\""),
        "{text}"
    );
    // Another tool, other numbers.
    let target = Target::Toolpath {
        setup: "s1".into(),
        at: Some(0),
        id: "t2".into(),
        name: Some("Big".into()),
        tool: "shop#flat-10".into(),
    };
    d.apply(
        l.apply_template(
            &r("fluut/pocket-default"),
            &target,
            &tools,
            &mut || unreachable!(),
        )
        .unwrap(),
    )
    .unwrap();
    let p = d.project();
    assert_eq!(p.setups[0].toolpaths[0].id, "t2");
    assert_eq!(num(p, "t2", "passes.stepover"), 4.0);
    assert_eq!(
        p.toolpath("t2").unwrap().1.params.get("passes.step_down"),
        Some(&PValue::Num(Num::int(3)))
    );
}

#[test]
fn setup_template_creates_its_toolpaths_in_order() {
    let (l, tools) = setup();
    let mut n = 0;
    let e = l
        .apply_template(
            &r("user/sheet"),
            &Target::Setup {
                at: None,
                id: "s2".into(),
                name: Some("Sheet".into()),
                tool: "shop#flat-6".into(),
            },
            &tools,
            &mut || {
                n += 1;
                format!("t{n}")
            },
        )
        .unwrap();
    let mut d = Document::new(project());
    d.apply(e).unwrap();
    let s = d.project().setup("s2").unwrap();
    assert_eq!(s.name, "Sheet");
    assert_eq!(s.kind, Some(SetupKind::ThreeAxis));
    assert_eq!(s.material.as_deref(), Some("MDF"));
    let ids: Vec<_> = s
        .toolpaths
        .iter()
        .map(|t| (t.id.as_str(), t.name.as_str()))
        .collect();
    assert_eq!(ids, [("t1", "Pockets"), ("t2", "Cut out")]);
    assert_eq!(s.toolpaths[1].tool, "shop#flat-10");
    assert_eq!(num(d.project(), "t2", "passes.step_down"), 5.0);
    assert_eq!(num(d.project(), "t1", "passes.step_down"), 5.0);
    assert_eq!(s.toolpaths[1].template.as_deref(), Some("user/sheet@1.0"));
    // One undo step removes the Setup and its toolpaths.
    d.undo().unwrap();
    assert_eq!(d.project(), &project());
}

#[test]
fn later_template_edits_leave_toolpaths_alone() {
    let (mut l, tools) = setup();
    let target = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t1".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    let mut d = Document::new(project());
    d.apply(
        l.apply_template(
            &r("user/mdf-pocket"),
            &target,
            &tools,
            &mut || unreachable!(),
        )
        .unwrap(),
    )
    .unwrap();
    let before = d.project().clone();
    l.add(
        DefKind::Template,
        LayerKind::User,
        "mdf 1.1",
        &MDF.replace("version = \"1.0\"", "version = \"1.1\"")
            .replace("stock_to_leave = 0.2", "stock_to_leave = 0.5"),
    )
    .unwrap();
    assert_eq!(d.project(), &before);
    // Applying again uses the new version.
    let target = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t2".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    d.apply(
        l.apply_template(
            &r("user/mdf-pocket@1"),
            &target,
            &tools,
            &mut || unreachable!(),
        )
        .unwrap(),
    )
    .unwrap();
    assert_eq!(num(d.project(), "t1", "passes.stock_to_leave"), 0.2);
    assert_eq!(num(d.project(), "t2", "passes.stock_to_leave"), 0.5);
}

#[test]
fn template_errors() {
    let (mut l, tools) = setup();
    let add = |l: &mut Library, id: &str, body: &str| {
        l.add(
            DefKind::Template,
            LayerKind::User,
            id,
            &format!("format = \"fluut.template/1\"\nid = \"{id}\"\nversion = \"1.0\"\n{body}"),
        )
        .unwrap();
    };
    add(
        &mut l,
        "user/retype",
        "kind = \"toolpath\"\nextends = \"fluut/pocket-default@1\"\n[toolpath]\ntype = \"contour_2d\"",
    );
    add(&mut l, "user/nokind", "[toolpath]\ntype = \"pocket_2d\"");
    add(
        &mut l,
        "user/badexpr",
        "kind = \"toolpath\"\n[toolpath]\ntype = \"pocket_2d\"\n[toolpath.passes]\nstepover = \"tool.diameter *\"",
    );
    add(
        &mut l,
        "user/unknown",
        "kind = \"toolpath\"\n[toolpath]\ntype = \"pocket_2d\"\n[toolpath.passes]\nzigzag = 1",
    );
    add(
        &mut l,
        "user/geom",
        "kind = \"setup\"\n[setup]\ngeometry = { bodies = [\"b-1\"] }",
    );
    let tp = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t1".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    let st = Target::Setup {
        at: None,
        id: "s9".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    for (id, target, want) in [
        ("user/retype", &tp, "changes the toolpath type"),
        ("user/nokind", &tp, "`kind` is missing"),
        ("user/badexpr", &tp, "passes.stepover"),
        ("user/unknown", &tp, "zigzag"),
        ("user/geom", &st, "chosen when the template is applied"),
        ("user/sheet", &tp, "cannot be applied here"),
        ("user/none", &tp, "not found"),
    ] {
        let e = l
            .apply_template(&r(id), target, &tools, &mut || "x".into())
            .unwrap_err();
        assert!(e.to_string().contains(want), "{id}: {e}");
    }
    // A missing tool leaves its names without values.
    let tp = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t1".into(),
        name: None,
        tool: "shop#gone".into(),
    };
    let e = l
        .apply_template(&r("user/mdf-pocket"), &tp, &tools, &mut || "x".into())
        .unwrap_err();
    assert!(e.to_string().contains("has no value"), "{e}");
}

// ---- saving (#54) ----

use fluut_model::defs::Resolved;
use fluut_model::template::{Source, Template, instantiate, save_text, tied_heights};

/// A project with a Setup of two toolpaths made from the test templates.
fn built() -> (Project, Library, ToolStore) {
    let (l, tools) = setup();
    let mut p = project();
    let mut n = 0;
    let mut next = || {
        n += 1;
        format!("t{}", n + 10)
    };
    let e = l
        .apply_template(
            &r("user/sheet@1"),
            &Target::Setup {
                at: None,
                id: "s2".into(),
                name: Some("Sheet job".into()),
                tool: "shop#flat-6".into(),
            },
            &tools,
            &mut next,
        )
        .unwrap();
    let mut d = Document::new(p.clone());
    d.apply(e).unwrap();
    p = d.project().clone();
    (p, l, tools)
}

#[test]
fn a_toolpath_saves_as_a_template_without_tool_or_ids_and_applies_the_same() {
    let (p, _, tools) = built();
    let from = p.setup("s2").unwrap().toolpaths[0].id.clone();
    let text = save_text(&p, Source::Toolpath(&from), "user/my-pocket", "My pocket").unwrap();
    assert!(text.contains("kind    = \"toolpath\""), "{text}");
    assert!(!text.contains("tool ="), "{text}");
    assert!(!text.contains(&format!("id = \"{from}\"")), "{text}");
    // The loader reads it back, and applying it makes the same toolpath.
    let mut l = Library::new();
    l.add(DefKind::Template, LayerKind::User, "saved", &text)
        .unwrap();
    let info = l.template_infos();
    assert_eq!(info.len(), 1);
    assert_eq!(info[0].name, "My pocket");
    assert_eq!(info[0].kind.as_deref(), Some("toolpath"));
    let target = Target::Toolpath {
        setup: "s1".into(),
        at: None,
        id: "t1".into(),
        name: None,
        tool: "shop#flat-6".into(),
    };
    let e = l
        .apply_template(&r("user/my-pocket"), &target, &tools, &mut || String::new())
        .unwrap();
    let mut d = Document::new(project());
    d.apply(e).unwrap();
    let got = &d.project().toolpath("t1").unwrap().1.clone();
    let was = p.toolpath(&from).unwrap().1;
    assert_eq!(got.params, was.params);
    assert_eq!(got.name, was.name);
    assert_eq!(got.tool, "shop#flat-6");
}

#[test]
fn a_setup_template_may_hold_a_table_with_a_mode_key() {
    let (mut l, _) = setup();
    l.add(
        DefKind::Template,
        LayerKind::User,
        "idx",
        "format = \"fluut.template/1\"\nid = \"user/idx\"\nversion = \"1.0\"\nkind = \"setup\"\n\
         [setup]\nindex_angle = { mode = \"absolute\", value = 90 }\n",
    )
    .unwrap();
    let t = l.template(&r("user/idx")).unwrap();
    let a = &t.resolved.table["setup"]["index_angle"];
    assert_eq!(a["mode"].as_str(), Some("absolute"));
    assert_eq!(a["value"].as_integer(), Some(90));
}

#[test]
fn picked_faces_and_edges_are_not_saved_but_the_other_settings_are() {
    let (p, _, _) = built();
    let from = p.setup("s2").unwrap().toolpaths[0].id.clone();
    let mut d = Document::new(p);
    for (k, v) in [
        ("geometry.drive_faces", "[{ face = \"f-1\" }]"),
        ("passes.stock_to_leave", "0.3"),
    ] {
        d.apply(fluut_model::edit::Edit::set_toolpath_field(
            &from,
            k,
            Some(v),
        ))
        .unwrap();
    }
    let p = d.project().clone();
    assert!(
        p.toolpath(&from)
            .unwrap()
            .1
            .params
            .get("geometry.drive_faces")
            .is_some()
    );
    for source in [Source::Toolpath(&from), Source::Setup("s2")] {
        let text = save_text(&p, source, "user/x", "X").unwrap();
        assert!(
            !text.contains("drive_faces") && !text.contains("f-1"),
            "{text}"
        );
        assert!(text.contains("stock_to_leave"), "{text}");
    }
}

#[test]
fn tied_heights_are_not_saved_and_the_user_can_be_told_which() {
    let (p, _, _) = built();
    let from = p.setup("s2").unwrap().toolpaths[0].id.clone();
    let name = p.setup("s2").unwrap().toolpaths[0].name.clone();
    assert_eq!(tied_heights(&p, Source::Setup("s2")), []);
    let mut d = Document::new(p);
    for (k, v) in [
        (
            "heights.top",
            "{ ref = { face = \"f-0.1\", name = \"Lid\" }, offset = 3 }",
        ),
        ("heights.retract", "{ ref = { vertex = \"v-0.1\" } }"),
        ("heights.clearance", "{ ref = \"stock_top\", offset = 77 }"),
    ] {
        let edit = fluut_model::edit::Edit::set_toolpath_field(&from, k, Some(v));
        d.apply(edit).unwrap();
    }
    let p = d.project().clone();
    for source in [Source::Toolpath(&from), Source::Setup("s2")] {
        let text = save_text(&p, source, "user/x", "X").unwrap();
        for gone in ["f-0.1", "v-0.1", "Lid", "retract"] {
            assert!(!text.contains(gone), "{gone}: {text}");
        }
        assert!(text.contains("77"), "{text}");
        assert_eq!(
            tied_heights(&p, source),
            [
                (name.clone(), "heights.retract".to_owned()),
                (name.clone(), "heights.top".to_owned())
            ]
        );
    }
}

/// A template written by hand: nothing of a model fits the next project.
#[test]
fn a_template_with_a_tied_height_is_refused() {
    let (_, tools) = setup();
    let src = "[toolpath]\ntype = \"pocket_2d\"\n[toolpath.heights]\n\
               bottom = { ref = { face = \"f-0.1\" } }\n";
    let t = Template {
        layer: "user/x@1.0".into(),
        resolved: Resolved {
            table: src.parse().unwrap(),
            ..Resolved::default()
        },
    };
    let e = instantiate(&t, "t1", None, "", &tools).unwrap_err();
    assert!(e.msg.contains("`heights.bottom` is tied to a model"), "{e}");
}

#[test]
fn a_setup_saves_as_a_template_without_geometry_and_applies_the_same() {
    let (mut p, _, tools) = built();
    // Give the Setup a geometry selection: it must not be saved.
    let mut s = p.setup("s2").unwrap().clone();
    s.geometry = Some(fluut_model::project::GeometrySel {
        bodies: Some(vec!["b1".into()]),
        ..Default::default()
    });
    let at = p.setup_index("s2").unwrap();
    p.setups[at] = Arc::new(s);
    let text = save_text(&p, Source::Setup("s2"), "user/sheet-copy", "Sheet copy").unwrap();
    assert!(text.contains("kind    = \"setup\""), "{text}");
    assert!(!text.contains("geometry"), "{text}");
    assert!(!text.contains("based_on"), "{text}");
    let mut l = Library::new();
    l.add(DefKind::Template, LayerKind::Project, "saved", &text)
        .unwrap();
    // Two entries come back: the toolpaths of the Setup, in order.
    let target = Target::Setup {
        at: None,
        id: "s7".into(),
        name: Some("Again".into()),
        tool: String::new(),
    };
    let mut n = 0;
    let mut next = || {
        n += 1;
        format!("t{n}")
    };
    let e = l
        .apply_template(&r("user/sheet-copy"), &target, &tools, &mut next)
        .unwrap();
    let mut d = Document::new(Project::new("T", "fluut/generic-3axis-router@1"));
    d.apply(e).unwrap();
    let got = d.project().setup("s7").unwrap();
    let was = p.setup("s2").unwrap();
    assert_eq!(got.name, "Again");
    assert!(got.geometry.is_none());
    assert_eq!(got.stock, was.stock);
    assert_eq!(got.material, was.material);
    assert_eq!(got.toolpaths.len(), was.toolpaths.len());
    for (a, b) in got.toolpaths.iter().zip(&was.toolpaths) {
        assert_eq!((&a.name, &a.tool, &a.params), (&b.name, &b.tool, &b.params));
    }
}

#[test]
fn the_list_has_one_template_per_id_the_nearest_layer_wins_and_a_broken_one_says_why() {
    let (mut l, _) = setup();
    // A project template with the id and version of the user one.
    l.add(
        DefKind::Template,
        LayerKind::Project,
        "proj",
        &MDF.replace(
            "kind    = \"toolpath\"",
            "kind    = \"toolpath\"\nname = \"Project MDF\"",
        ),
    )
    .unwrap();
    l.add(
        DefKind::Template,
        LayerKind::User,
        "broken",
        "format = \"fluut.template/1\"\nid = \"user/broken\"\nversion = \"1.0\"\nextends = \"user/nothing@1\"\n",
    )
    .unwrap();
    let info = l.template_infos();
    let ids: Vec<_> = info.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids.iter().filter(|i| **i == "user/mdf-pocket").count(), 1);
    let base = info
        .iter()
        .find(|t| t.id == "fluut/pocket-default")
        .unwrap();
    assert_eq!(base.layer, LayerKind::BuiltIn);
    assert_eq!(base.toolpath_type.as_deref(), Some("pocket_2d"));
    let mdf = info.iter().find(|t| t.id == "user/mdf-pocket").unwrap();
    assert_eq!(mdf.layer, LayerKind::Project);
    assert_eq!(mdf.source, "proj");
    assert_eq!(mdf.name, "Project MDF");
    assert_eq!(mdf.reference, "user/mdf-pocket@1.0");
    let bad = info.iter().find(|t| t.id == "user/broken").unwrap();
    assert!(bad.problem.is_some() && bad.kind.is_none());
    // Lowest layer first.
    assert!(info.windows(2).all(|w| w[0].layer <= w[1].layer));
}

/// A list of tools is the settings of the template (D19 §4.2): it comes
/// back with its tools, and the default tool of the type is not added.
#[test]
fn a_template_keeps_a_list_of_tools() {
    let (mut l, tools) = setup();
    let list = "[{ tool = \"shop#flat-10\", stepover = \"0.4*tool.diameter\" }, \
                { tool = \"shop#flat-6\", stepover = \"0.4*tool.diameter\", step_down = 2 }]";
    let text = format!(
        "format = \"fluut.template/1\"\nid = \"user/two\"\nversion = \"1.0\"\n\
         kind = \"toolpath\"\n[toolpath]\ntype = \"pocket_2d\"\nname = \"Two\"\n\
         [toolpath.passes]\ntools = {list}\n"
    );
    l.add(DefKind::Template, LayerKind::User, "two", &text)
        .unwrap();
    let made = |l: &Library, id: &str| {
        let target = Target::Toolpath {
            setup: "s1".into(),
            at: None,
            id: "t1".into(),
            name: None,
            tool: "shop#flat-6".into(),
        };
        let e = l.apply_template(&r(id), &target, &tools, &mut || unreachable!());
        fluut_model::edit::apply(&project(), &e.unwrap()).unwrap().0
    };
    let p = made(&l, "user/two@1");
    let t = p.toolpath("t1").unwrap().1;
    assert_eq!(t.tool, "");
    let list = t.tool_list().unwrap();
    let step = |i: usize| list[i].get("stepover").and_then(PValue::num);
    // Each expression is for the tool of its own item.
    assert_eq!((step(0), step(1)), (Some(0.4 * 10.0), Some(0.4 * 6.0)));
    assert!(fluut_model::validate::tool_list(t).is_empty());
    let text = save_text(&p, Source::Toolpath("t1"), "user/again", "Two").unwrap();
    l.add(DefKind::Template, LayerKind::User, "again", &text)
        .unwrap();
    let q = made(&l, "user/again@1");
    assert_eq!(q.toolpath("t1").unwrap().1.tool_list(), Some(list));
}

/// Saves Setup `id` of `p` as a template, makes a Setup from it in a project
/// of its own, and compares what the two resolve to (#219).
fn saved_again(p: &Project, id: &str) -> (String, Setup) {
    let (_, tools) = setup();
    let text = save_text(p, Source::Setup(id), "user/x", "X").unwrap();
    assert!(!text.contains("based_on"), "{text}");
    let mut l = Library::new();
    l.add(DefKind::Template, LayerKind::User, "saved", &text)
        .unwrap();
    let target = Target::Setup {
        at: None,
        id: "new".into(),
        name: None,
        tool: String::new(),
    };
    let mut n = 0;
    let e = l
        .apply_template(&r("user/x"), &target, &tools, &mut || {
            n += 1;
            format!("n{n}")
        })
        .unwrap_or_else(|e| panic!("{e}\n{text}"));
    let mut d = Document::new(Project::new("T", &p.machine));
    d.apply(e).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    let was = resolve_setup(p, id).unwrap();
    let got = resolve_setup(d.project(), "new").unwrap();
    assert_eq!(got.diagnostics, Vec::new(), "{text}");
    assert_eq!(got.kind, was.kind, "{text}");
    assert_eq!(got.material, was.material, "{text}");
    assert_eq!(got.work_offset, was.work_offset, "{text}");
    assert_eq!(got.orientation, was.orientation, "{text}");
    assert_eq!(got.index_angle, was.index_angle, "{text}");
    // A template has no Setup before it: the stock carried over is its own.
    let stock = match was.stock {
        Some(StockSpec::FromPrevious) => was.carried_stock,
        ref s => s.clone(),
    };
    assert_eq!(got.stock, stock, "{text}");
    assert_eq!(got.zero, was.zero, "{text}");
    assert_eq!(got.sheet, was.sheet, "{text}");
    assert_eq!(got.cut_through, was.cut_through, "{text}");
    assert_eq!(got.clearance, was.clearance, "{text}");
    assert_eq!(got.fixtures, was.fixtures, "{text}");
    (text, d.project().setup("new").unwrap().clone())
}

/// A project of the Setups in `setups`, TOML.
fn chain(setups: &str) -> Project {
    let text = format!(
        "format = \"fluut.project/1\"\nname = \"T\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-4axis-router@1\"\n{setups}"
    );
    read(&text).unwrap().project
}

/// A template from a Setup that is based on another one holds what it takes
/// from it, through a chain too (#219).
#[test]
fn a_template_of_a_three_axis_setup_holds_what_it_inherits() {
    let p = chain(
        r#"
[[setup]]
id = "s1"
material = "MDF"
work_offset = "G55"
stock = { kind = "block", margin = [2, 2, 1] }
zero = { method = "stock_top_centre" }
fixtures = [{ kind = "vise", jaw_axis = "+Y", opens = "X", jaw_height = 30, width = 100, height = 40, thickness = 20, depth = 30 }]

[[setup]]
id = "s2"
based_on = "s1"
clearance = { kind = "plane", offset = 7 }

[[setup]]
id = "s3"
based_on = "s2"
material = "Beech"
"#,
    );
    let (_, s) = saved_again(&p, "s3");
    assert_eq!(s.work_offset.as_deref(), Some("G55"));
    // What nobody set stays a default.
    assert_eq!(s.kind, None);
    assert_eq!(s.orientation, None);
    assert_eq!(s.index_angle, None);
    assert_eq!(s.cut_through, None);
}

#[test]
fn a_template_of_an_indexed_setup_holds_what_it_inherits() {
    let p = chain(
        r#"
[[setup]]
id = "s1"
kind = "indexed"
material = "MDF"
orientation = { rotary_axis = "+X" }
index_angle = { mode = "absolute", value = 30 }
stock = { kind = "block", margin = [5, 5, 1] }
zero = { x = "stock_right" }

[[setup]]
id = "s2"
based_on = "s1"
index_angle = { mode = "relative", value = 90 }
stock = { kind = "from_previous" }

[[setup]]
id = "s3"
based_on = "s2"
"#,
    );
    let (text, _) = saved_again(&p, "s2");
    assert!(!text.contains("from_previous"), "{text}");
    assert!(!text.contains("relative"), "{text}");
    saved_again(&p, "s3");
}

#[test]
fn a_template_of_a_rotary_setup_holds_what_it_inherits() {
    let p = chain(
        r#"
[[setup]]
id = "s1"
kind = "rotary"
material = "MDF"
orientation = { rotary_axis = "-X" }
stock = { kind = "cylinder", radius = 20, length = 100 }
clearance = { kind = "cylinder", radius = 30 }

[[setup]]
id = "s2"
based_on = "s1"
work_offset = "G56"
"#,
    );
    let (_, s) = saved_again(&p, "s2");
    assert_eq!(s.zero, None);
}

#[test]
fn a_template_of_a_sheet_holds_what_it_inherits() {
    let p = chain(
        r#"
[[setup]]
id = "s1"
kind = "sheet"
material = "MDF"
sheet = { width = 600, length = 400, thickness = 18 }
cut_through = 0.3
zero = { method = "sheet", at = "centre", z = "top" }

[[setup]]
id = "s2"
based_on = "s1"

[[setup]]
id = "s3"
based_on = "s2"
work_offset = "G55"
"#,
    );
    let (_, s) = saved_again(&p, "s3");
    assert_eq!(s.stock, None);
    assert_eq!(s.orientation, None);
}

/// A Setup of another kind than the one it is based on takes what that one
/// resolved to, a default of the other kind included.
#[test]
fn a_template_holds_a_default_that_came_from_a_parent_of_another_kind() {
    let p = chain(
        r#"
[[setup]]
id = "s1"

[[setup]]
id = "s2"
based_on = "s1"
kind = "indexed"
orientation = { rotary_axis = "+X" }
zero = { x = "stock_left" }
stock = { kind = "block", margin = [1, 1, 1] }
"#,
    );
    saved_again(&p, "s2");
}
