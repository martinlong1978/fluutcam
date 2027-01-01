// SPDX-License-Identifier: MIT OR Apache-2.0

//! The object API (D12b) on the reference projects, and the spec 09 §9.5
//! example.

mod support;

use fluut_model::params::PValue;
use fluut_model::project::write;
use fluut_script::{Console, ErrorKind, RunOptions, run};
use std::sync::Arc;
use support::*;

/// Spec 09 §9.5, verbatim.
const SPEC_EXAMPLE: &str = r#"//! fluut >= 1.0
// Drill every vertical hole of 6 mm or smaller in the top setup.
let p = fluut.project;
let top = p.setups[0];

let holes = [];
for body in p.model.bodies {
    for f in body.faces {
        if f.kind == "cylinder" && f.params.radius <= 3.0 && f.params.axis_is_vertical {
            holes.push(f.id);
        }
    }
}

top.add_toolpath("drill", #{
    tool: "user/drills#d6",
    geometry: #{ drive_faces: holes },
    passes: #{ cycle: "peck", peck_depth: 2.0 },
});
fluut.log(`Added drilling for ${holes.len} holes`);
"#;

#[test]
fn spec_example() {
    let (s, _, perm) = open("holes", "spec_example");
    // This build is older than 1.0: the header refuses it with a clear message.
    let c = Arc::new(Console::new());
    let o = run(
        SPEC_EXAMPLE,
        Some(s),
        opts(perm.clone(), small()),
        c.clone(),
    );
    let e = o.result.unwrap_err();
    assert_eq!(e.kind, ErrorKind::Version);
    assert!(e.message.contains("1.0"), "{e}");
    // As FluutCAM 1.0 it runs.
    let o = run(
        SPEC_EXAMPLE,
        o.session,
        RunOptions {
            version: "1.0.0".into(),
            ..opts(perm, Default::default())
        },
        c.clone(),
    );
    ok(&o, &c);
    let s = o.session.unwrap();
    let setup = &s.project.setups[0];
    let t = setup.toolpaths.last().unwrap();
    assert_eq!(t.kind().as_str(), "drill");
    assert_eq!(t.tool, "user/drills#d6");
    assert_eq!(
        t.params.get("passes.peck_depth").and_then(PValue::num),
        Some(2.0)
    );
    let Some(PValue::Selection(sel)) = t.params.get("geometry.drive_faces") else {
        panic!("no selection");
    };
    assert!(!sel.is_empty());
    assert!(
        c.text()
            .contains(&format!("Added drilling for {} holes", sel.len())),
        "{}",
        c.text()
    );
    assert_eq!(o.undo.unwrap().label, "Script test.rhai");
}

/// #95: a script meets the same refusal as the window: no rotary Setup on
/// a machine without a rotary axis, by adding one or by changing a kind,
/// and no change to such a machine while rotary Setups exist.
#[test]
fn scripts_cannot_put_a_rotary_setup_on_a_three_axis_machine() {
    let (s, _dir, perm) = open("block", "rotary_refused");
    let (o, c) = on(
        r#"
        let p = fluut.project;
        try { p.add_setup(#{ name: "Turn", kind: "rotary" }) } catch (e) { print(e) }
        let top = p.setup("s1");
        try { top.kind = "indexed" } catch (e) { print(e) }
        print(p.setups.len);
        p.machine = "fluut/generic-4axis-router@1";
        top.kind = "indexed";
        try { p.machine = "fluut/generic-3axis-router@1" } catch (e) { print(e) }
        print(p.machine);
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l.len(), 5, "{l:?}");
    for m in &l[..2] {
        assert!(
            m.contains("`fluut/generic-3axis-router@1` has no rotary axis")
                && m.contains("change the project machine first"),
            "{m}"
        );
    }
    assert_eq!(l[2], "1");
    assert!(
        l[3].contains("`Top`") && l[3].contains("change their kind or delete them first"),
        "{}",
        l[3]
    );
    assert_eq!(l[4], "fluut/generic-4axis-router@1");
}

#[test]
fn project_members() {
    let (s, dir, perm) = open("block", "project_members");
    let (o, c) = on(
        r#"
        let p = fluut.project;
        print(p.name); print(p.units); print(type_of(p.path));
        print(p.setups.len); print(p.toolpaths.len);
        print(p.setup("Top").id); print(p.setup("s1").name);
        print(p.toolpath("Cut out").id); print(p.toolpath("t1").name);
        try { p.setup("nope") } catch (e) { print(e) }
        p.name = "Renamed"; p.units = "inch";
        print(p.name); print(p.units);
        let s2 = p.add_setup(#{ name: "Second", based_on: "s1", stock: #{ kind: "from_previous" } });
        print(s2.id); print(p.setups.len);
        let s3 = p.add_setup(#{});
        print(s3.name);
        try { p.add_setup(#{ colour: "red" }) } catch (e) { print(e) }
        try { p.units = "furlong" } catch (e) { print(e) }
        print(fluut.has_project);
        print(fluut.library.posts.contains("fluut/linuxcnc@1.7"));
        print(fluut.library.machines.len > 0);
        print(fluut.library.tool("shop#flat-6").diameter);
        print(fluut.library.tools("shop").len > 0);
        print(fluut.library.tool("shop#nope"));
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let lines: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(
        &lines[..9],
        [
            "Block", "mm", "string", "1", "3", "s1", "Top", "t3", "Pocket"
        ]
    );
    assert!(
        lines[9].contains("no Setup has the id or name `nope`"),
        "{}",
        lines[9]
    );
    assert_eq!(&lines[10..14], ["Renamed", "inch", "s2", "2"]);
    assert_eq!(lines[14], "Setup 3");
    assert!(lines[15].contains("colour"), "{}", lines[15]);
    assert!(lines[16].contains("furlong"), "{}", lines[16]);
    assert_eq!(&lines[17..], ["true", "true", "true", "6.0", "true", ""]);
    let s = o.session.unwrap();
    assert_eq!(s.project.setups.len(), 3);
    assert_eq!(s.project.setups[1].based_on.as_deref(), Some("s1"));
    let _ = dir;
}

#[test]
fn setup_members_resolve_and_inherit() {
    let (s, _, perm) = open("block", "setup_members");
    let (o, c) = on(
        r#"
        let p = fluut.project;
        let top = p.setups[0];
        print(top.kind); print(top.material); print(top.stock); print(top.zero);
        print(top.is_inherited("material")); print(top.origin("zero")); print(top.origin("clearance"));
        let child = p.add_setup(#{ name: "Child", based_on: "s1" });
        print(child.material); print(child.is_inherited("material")); print(child.origin("material"));
        child.material = "Oak";
        print(child.material); print(child.origin("material"));
        child.reset("material");
        print(child.material);
        top.stock = #{ kind: "block", margin: ["0.25in", "5mm", 0] };
        print(top.stock);
        top.material = ();
        print(top.material);
        try { top.colour = 1 } catch (e) { print("no colour") }
        try { top.stock = #{ kind: "blob" } } catch (e) { print(e) }
        try { top.is_inherited("name") } catch (e) { print("not inheritable") }
        print(top.toolpaths.len); print(top.toolpath("Pocket").id);
        child.remove();
        print(p.setups.len);
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l[0], "three_axis");
    assert_eq!(l[1], "MDF");
    assert!(
        l[2].contains("\"block\"") && l[2].contains("margin"),
        "{}",
        l[2]
    );
    assert!(l[3].contains("stock_top_corner"), "{}", l[3]);
    assert_eq!(&l[4..7], ["false", "local", "default"]);
    assert_eq!(&l[7..10], ["MDF", "true", "s1"]);
    assert_eq!(&l[10..12], ["Oak", "local"]);
    assert_eq!(l[12], "MDF");
    assert!(l[13].contains("6.35") && l[13].contains("5.0"), "{}", l[13]);
    assert_eq!(l[14], "");
    assert_eq!(l[15], "no colour");
    assert!(l[16].contains("blob"), "{}", l[16]);
    assert_eq!(&l[17..], ["not inheritable", "3", "t1", "1"]);
}

#[test]
fn toolpath_members() {
    let (s, _, perm) = open("block", "toolpath_members");
    let (o, c) = on(
        r#"
        let t = fluut.project.toolpath("t1");
        print(t.id); print(t.type); print(t.name); print(t.tool); print(t.enabled);
        print(t.template); print(t.setup.id);
        print(t.passes.stepover); print(t.passes["step_down"]); print(t.passes.pattern);
        print(t.linking.ramp);
        print(t.passes.keys());
        print(t.passes.fields().contains("stepover"));
        print(t.passes.to_map());
        t.passes.stepover = "0.1in";
        print(t.passes.stepover);
        t.linking.ramp.angle_deg = 5;
        print(t.linking.ramp);
        t.passes.stepover = ();
        print(t.passes.stepover);
        try { t.passes.stepover_x = 1 } catch (e) { print(e) }
        try { t.passes.stepover = "wide" } catch (e) { print("bad value") }
        try { t.type = "drill" } catch (e) { print("read-only") }
        t.name = "P"; t.enabled = false; t.tool = "shop#ball-6";
        print(t.name); print(t.enabled); print(t.tool);
        t.passes = #{ step_down: 3.0 };
        print(t.passes.to_map());
        let n = fluut.project.setups[0].add_toolpath("contour_2d", #{
            name: "Outline",
            tool: "shop#flat-6",
            geometry: #{ drive_faces: ["f-494.0", fluut.project.model.body("b-494").face("f-494.1")] },
            heights: #{ bottom: #{ ref: "stock_bottom", offset: -0.2 } },
            passes: #{ step_down: "5mm" },
        });
        print(n.id); print(n.geometry.drive_faces); print(n.passes.step_down);
        try { fluut.project.setups[0].add_toolpath("contour_2d", #{ passes: #{ nope: 1 } }) } catch (e) { print(e) }
        try { fluut.project.setups[0].add_toolpath("whirl", #{}) } catch (e) { print(e) }
        try { fluut.project.setups[0].add_toolpath("drill", #{ colour: 1 }) } catch (e) { print(e) }
        n.remove();
        print(fluut.project.toolpaths.len);
        try { n.name } catch (e) { print(e) }
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(
        &l[..7],
        ["t1", "pocket_2d", "Pocket", "shop#flat-6", "true", "", "s1"]
    );
    assert_eq!(&l[7..10], ["2.4", "4.0", ""]);
    assert!(
        l[10].contains("helix") && l[10].contains("angle_deg"),
        "{}",
        l[10]
    );
    assert_eq!(
        l[11],
        r#"["stepover", "step_down", "stock_to_leave", "stock_to_leave_axial"]"#
    );
    assert_eq!(l[12], "true");
    assert!(l[13].contains("\"stepover\": 2.4"), "{}", l[13]);
    assert_eq!(l[14], format!("{}", 0.1 * 25.4));
    assert!(l[15].contains("\"angle_deg\": 5"), "{}", l[15]);
    assert_eq!(l[16], "");
    assert!(
        l[17].contains("passes.stepover_x") && l[17].contains("pocket_2d"),
        "{}",
        l[17]
    );
    assert_eq!(&l[18..20], ["bad value", "read-only"]);
    assert_eq!(&l[20..23], ["P", "false", "shop#ball-6"]);
    assert_eq!(l[23], r#"#{"step_down": 3.0}"#);
    assert_eq!(l[24], "t4");
    assert_eq!(l[25], r#"[#{"face": "f-494.0"}, #{"face": "f-494.1"}]"#);
    assert_eq!(l[26], "5.0");
    assert!(l[27].contains("passes.nope"), "{}", l[27]);
    assert!(l[28].contains("whirl"), "{}", l[28]);
    assert!(l[29].contains("colour"), "{}", l[29]);
    assert_eq!(l[30], "3");
    assert!(l[31].contains("no longer in the project"), "{}", l[31]);
}

#[test]
fn values_round_trip_through_scripts() {
    // Reading every Setup and toolpath key and writing it back changes
    // nothing: file keys and script properties are one to one.
    for name in ["block", "boss", "holes", "plate", "plate2d", "ridge"] {
        let (s, _, perm) = open(name, &format!("round_trip_{name}"));
        let before = write(&s.project);
        let (o, c) = on(
            r#"
            for s in fluut.project.setups {
                s.name = s.name;
                for t in s.toolpaths {
                    t.name = t.name;
                    t.tool = t.tool;
                    for g in [t.tool_params, t.geometry, t.heights, t.passes, t.linking] {
                        for k in g.keys() { g[k] = g[k]; }
                    }
                }
            }
            "#,
            s,
            perm,
        );
        ok(&o, &c);
        assert_eq!(write(&o.session.unwrap().project), before, "{name}");
    }
}

#[test]
fn model_bodies_and_faces() {
    let (s, _, perm) = open("holes", "model_members");
    let (o, c) = on(
        r#"
        let m = fluut.project.model;
        print(m.sources);
        let b = m.bodies[0];
        print(b.id); print(b.name); print(b.source); print(b.kind);
        print(m.body("holes").id);
        print(b.bounds.min.len);
        let cyl = b.faces.filter(|f| f.kind == "cylinder");
        print(cyl.len > 0);
        let f = cyl[0];
        print(f.body); print(f.params.keys());
        print(f.bounds.max[2] >= f.bounds.min[2]);
        print(b.face(f.id).id == f.id);
        try { b.face("f-1.999") } catch (e) { print("no face") }
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert!(
        l[0].contains("holes.step") && l[0].contains("\"step\""),
        "{}",
        l[0]
    );
    assert_eq!(
        &l[1..8],
        ["b-612", "holes", "g1", "solid", "b-612", "3", "true"]
    );
    assert_eq!(l[8], "b-612");
    assert_eq!(
        l[9],
        r#"["axis", "axis_is_vertical", "diameter", "inside", "origin", "radius"]"#
    );
    assert_eq!(&l[10..], ["true", "true", "no face"]);
}

#[test]
fn import_reimport_and_save() {
    let (s, dir, perm) = open("block", "import");
    std::fs::copy(dir.join("block.step"), dir.join("again.step")).unwrap();
    let (o, c) = on(
        r#"
        let m = fluut.project.model;
        let b = m.import_file("again.step");
        print(b.len); print(m.sources.len); print(m.sources[1].path);
        let r = m.reimport("g1");
        print(r.matched > 0); print(r.unmatched);
        try { m.import_file("nope.step") } catch (e) { print("missing") }
        try { m.import_file("x.obj") } catch (e) { print(e) }
        try { m.import_file("../../../../etc/hosts.stl", "mm") } catch (e) { print(e) }
        fluut.project.save_as("sub/copy.fluut");
        print(fluut.project.path.ends_with("copy.fluut"));
        print(m.sources[0].path);
        fluut.project.save();
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(&l[..3], ["1", "2", "again.step"]);
    assert_eq!(&l[3..6], ["true", "[]", "missing"]);
    assert!(l[6].contains("not a STEP"), "{}", l[6]);
    assert!(l[7].contains("permission denied"), "{}", l[7]);
    assert_eq!(&l[8..], ["true", "../block.step"]);
    let saved = std::fs::read_to_string(dir.join("sub/copy.fluut")).unwrap();
    assert!(saved.contains("path = \"../block.step\""), "{saved}");
    assert!(saved.contains("path = \"../again.step\""), "{saved}");
    // The copy opens, with its geometry.
    let s = fluut_core::Session::open(&dir.join("sub/copy.fluut"), &[]).unwrap();
    assert!(s.warnings.iter().all(|w| !w.is_error()), "{:?}", s.warnings);
}

#[test]
fn new_project_open_and_csv() {
    let d = tmp("open_csv");
    let block = reference("block", "open_csv_ref");
    std::fs::write(d.join("holes.csv"), "x,y,name\n1,2.5,\"a, b\"\n3,,c\n").unwrap();
    let perm = fluut_script::Permissions {
        project_dir: Some(d.clone()),
        allowed_paths: vec![block.clone()],
        ..Default::default()
    };
    let c = Arc::new(Console::new());
    let src = format!(
        r#"
        print(fluut.has_project);
        let rows = fluut.read_csv("holes.csv");
        print(rows);
        let p = fluut.new_project("inch");
        print(p.units); print(p.setups.len); print(p.path);
        print(p.machine);
        p.machine = "fluut/generic-4axis-router@1";
        print(p.machine);
        try {{ p.machine = "user/none@1" }} catch (e) {{ print("unknown machine") }}
        try {{ p.machine = "" }} catch (e) {{ print("no machine") }}
        let r = fluut.new_project("mm", "fluut/generic-4axis-router@1");
        print(r.machine);
        try {{ fluut.new_project("mm", "user/none@1") }} catch (e) {{ print(e) }}
        let p = fluut.new_project("inch");
        try {{ p.model.import_file("x.step") }} catch (e) {{ print("save first") }}
        let q = fluut.open({:?});
        print(q.name);
        try {{ p.name }} catch (e) {{ print("closed") }}
        try {{ fluut.read_csv("/etc/passwd") }} catch (e) {{ print("denied") }}
        try {{ fluut.open("/etc/passwd") }} catch (e) {{ print("denied") }}
        "#,
        block.join("block.fluut").to_string_lossy()
    );
    let o = run(&src, None, opts(perm, Default::default()), c.clone());
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l[0], "false");
    assert_eq!(
        l[1],
        r#"[#{"name": "a, b", "x": 1.0, "y": 2.5}, #{"name": "c", "x": 3.0, "y": ()}]"#
    );
    assert_eq!(
        &l[2..],
        [
            "inch",
            "0",
            "",
            "fluut/generic-3axis-router@1",
            "fluut/generic-4axis-router@1",
            "unknown machine",
            "no machine",
            "fluut/generic-4axis-router@1",
            "the project's machine `user/none@1` cannot be loaded: definition not found: \
             user/none@1. Add its file to the project's `machines` folder, or name a \
             machine FluutCAM has, such as `fluut/generic-3axis-router@1`",
            "save first",
            "Block",
            "closed",
            "denied",
            "denied"
        ]
    );
    assert_eq!(o.session.unwrap().project.name, "Block");
}

#[test]
fn templates() {
    let (s, dir, perm) = open("block", "templates");
    std::fs::create_dir_all(dir.join("templates")).unwrap();
    std::fs::write(
        dir.join("templates/rough.template.toml"),
        r#"format  = "fluut.template/1"
id      = "project/rough"
version = "1.0"
kind    = "toolpath"

[toolpath]
type = "pocket_2d"

[toolpath.passes]
stepover = "0.4*tool.diameter"
"#,
    )
    .unwrap();
    let s = fluut_core::Session::open(&s.path.clone().unwrap(), &[]).unwrap();
    let (o, c) = on(
        r#"
        print(fluut.library.templates);
        let t = fluut.project.setups[0].apply_template("project/rough", #{ tool: "shop#flat-6", name: "R" });
        print(t.name); print(t.type); print(t.passes.stepover); print(t.template);
        try { fluut.project.apply_template("project/rough") } catch (e) { print("not a setup template") }
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l[0], r#"["project/rough@1.0"]"#);
    assert_eq!(&l[1..3], ["R", "pocket_2d"]);
    assert!(
        (l[3].parse::<f64>().unwrap() - 2.4).abs() < 1e-9,
        "{}",
        l[3]
    );
    assert!(l[4].starts_with("project/rough"), "{}", l[4]);
    assert_eq!(l[5], "not a setup template");
}

#[test]
fn setup_fixtures_are_set_and_read_from_a_script() {
    let (s, _, perm) = open("block", "setup_fixtures");
    let (o, c) = on(
        r#"
        let top = fluut.project.setups[0];
        top.fixtures = [#{ kind: "chuck", diameter: 100, length: 20 }];
        print(top.fixtures.len);
        print(top.fixtures[0].kind);
        try { top.fixtures = [#{ kind: "vice" }] } catch (e) { print("rejected") }
        print(top.fixtures.len);
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l, ["1", "chuck", "rejected", "1"]);
}

/// A 3-axis Setup holds its stock with a vise and a clamp (#129).
#[test]
fn a_vise_is_set_and_read_from_a_script() {
    let (s, _, perm) = open("block", "setup_vise");
    let (o, c) = on(
        r#"
        let top = fluut.project.setups[0];
        top.fixtures = [
            #{ kind: "vise", opens: "Y", width: 100, height: 40, thickness: 20, depth: 5 },
            #{ kind: "clamp", min: [0, 90, -10], max: [20, 110, 0], turns: false },
        ];
        let vise = top.fixtures[0];
        print(`${vise.kind} ${vise.opens} ${vise.depth}`);
        print(top.fixtures[1].turns);
        try { vise.opens = "Z"; top.fixtures = [vise] } catch (e) { print("rejected") }
        print(top.fixtures.len);
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(l, ["vise Y 5", "false", "rejected", "2"]);
}

#[path = "../../fluut-io-craftx/tests/support/craftx.rs"]
mod craftx;
#[path = "../../fluut-cam/tests/support/step.rs"]
mod step;

/// `model.reimport` of a linked model gives each named pick's outcome,
/// the broken toolpaths and the report text (spec 03 §3.5 item 4).
#[test]
fn reimport_of_a_linked_model_returns_the_outcomes() {
    let d = tmp("linked_reimport");
    std::fs::write(d.join("model.craftx"), craftx::rev1().bytes()).unwrap();
    let mut s = fluut_core::Session::new_project(
        &d.join("p.fluut"),
        fluut_model::project::DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    s.import_model(&d.join("model.craftx")).unwrap();
    let b = s.project.geometry[0].bodies[0].id.clone();
    let st = b.strip_prefix("b-").unwrap().to_owned();
    let setup = s
        .add_setup(fluut_model::project::SetupKind::ThreeAxis, None, "Top")
        .unwrap();
    let tp = s
        .add_toolpath(&setup, fluut_model::ToolpathTypeId::Pocket2d, "Pocket")
        .unwrap();
    s.apply(fluut_model::edit::Edit::set_toolpath_field(
        &tp,
        "geometry.drive_faces",
        Some(&format!("[{{ face = \"f-{st}.10\" }}]")),
    ))
    .unwrap();
    // The floor's feature is replaced: its name is gone.
    let mut c = craftx::rev1();
    c.revision = 7;
    c.faces[10].name = "F9:floor".into();
    std::fs::write(d.join("model.craftx"), c.bytes()).unwrap();
    let perm = fluut_script::Permissions {
        project_dir: Some(d.clone()),
        ..Default::default()
    };
    let (o, c) = on(
        r#"
        let r = fluut.project.model.reimport("g1");
        let p = r.picks[0];
        print(p.outcome); print(p.toolpath_name); print(p.name); print(p.field);
        print(r.broken.len); print(r.revision); print(r.unchanged);
        print(p.text.contains("is not in the model any more"));
        print(r.text.contains("1 toolpath broken"));
        "#,
        s,
        perm,
    );
    ok(&o, &c);
    let l: Vec<String> = c.lines().into_iter().map(|(_, l)| l).collect();
    assert_eq!(
        l,
        [
            "missing",
            "Pocket",
            "F2:floor",
            "geometry.drive_faces",
            "1",
            "7",
            "false",
            "true",
            "true"
        ]
    );
}

/// A height that is tied to the model is the map of the file, both ways (D20
/// §8); a Face does for its table.
#[test]
fn a_height_tied_to_the_model() {
    let (s, _, perm) = open("block", "tied-height");
    let script = r#"
let p = fluut.project;
let t = p.toolpaths[0];
let floor = p.model.bodies[0].faces.filter(|f| f.kind == "plane" && f.params.normal_is_vertical)[0];
t.heights.bottom = #{ ref: floor, offset: "-0.5 mm" };
let h = t.heights.bottom;
print(h.ref.face == floor.id); print(h.offset);
h.offset = -1;
t.heights.bottom = h;
print(t.heights.bottom.ref.face == floor.id); print(t.heights.bottom.offset);
let v = floor.id; v.replace("f-", "v-");
t.heights.top = #{ ref: #{ vertex: v } };
print(t.heights.top.ref.vertex == v);
for bad in [
    #{ ref: #{ corner: "v-1.2" } },
    #{ ref: #{ vertex: "f-1.2" } },
    #{ ref: #{ body: "b-1" } },
    #{ ref: () },
] {
    try { t.heights.feed = bad; print("no error") } catch (e) { print("error") }
}
t.heights.bottom = #{ ref: "model_bottom" };
print(t.heights.bottom.ref);
"#;
    let con = Arc::new(Console::new());
    let o = run(script, Some(s), opts(perm, Default::default()), con.clone());
    let text = con.text();
    assert!(o.result.is_ok(), "{:?}\n{text}", o.result);
    let want = [
        "true",
        "-0.5",
        "true",
        "-1",
        "true",
        "error",
        "error",
        "error",
        "error",
        "model_bottom",
    ];
    assert_eq!(text.lines().collect::<Vec<_>>(), want);
}

/// A drawing on a Sheet by script: in, placed, a curve found by its layer and
/// picked, and out again (spec 09 §9.4).
#[test]
fn artwork_on_a_sheet() {
    let (s, dir, perm) = open("plate", "artwork");
    let c =
        |layer: &str, x: i32, r: i32| format!("0\nCIRCLE\n8\n{layer}\n10\n{x}\n20\n20\n40\n{r}\n");
    let text = format!(
        "0\nSECTION\n2\nENTITIES\n{}{}0\nENDSEC\n0\nEOF\n",
        c("Edge", 30, 20),
        c("Holes", 30, 4)
    );
    std::fs::write(dir.join("ring.dxf"), text).unwrap();
    let script = r#"
let p = fluut.project;
let s = p.add_setup(#{ name: "Panel", kind: "sheet", material: "Plywood",
    sheet: #{ width: 100, length: 80, thickness: 6 } });
let a = p.import_artwork("ring.dxf", "mm");
print(`${a.id} ${a.name} ${a.kind} ${a.source} ${p.artwork.len} ${p.artwork("ring") == a}`);
print(s.artwork.len);
s.place(a);
s.place(a, #{ anchor: "front_left", at: ["1in", 2], turn: 90 });
print(s.artwork[0]);
let hole = a.curves().filter(|c| c.layer == "Holes")[0];
print(`${hole.id} ${hole.kind} ${hole.radius} ${hole.hidden} ${hole.bounds.min}`);
let holes = p.add_artwork(#{ name: "Holes", source: a.source, layers: ["Holes"] });
s.place("Holes");
let tool = p.toolpaths[0].tool;
let t = s.add_toolpath("trace", #{ name: "All", tool: tool,
    geometry: #{ drive_curves: [a] }, heights: #{ bottom: #{ ref: "stock_top", offset: -1 } } });
print(t.geometry.drive_curves);
t.geometry.drive_curves = [hole.pick, holes];
print(t.geometry.drive_curves);
holes.name = "Small";
print(holes.name);
s.unplace("Small");
print(s.artwork.len);
for f in [
    || s.place("none"),
    || s.place(a, #{ size: 3 }),
    || p.import_artwork("ring.step"),
    || p.setups[0].place(a),
] {
    try { f.call(); print("no error") } catch (e) { print(`error: ${e}`) }
}
holes.remove();
print(p.artwork.len);
"#;
    let con = Arc::new(Console::new());
    let o = run(script, Some(s), opts(perm, Default::default()), con.clone());
    let text = con.text();
    assert!(o.result.is_ok(), "{:?}\n{text}", o.result);
    let want = [
        "a1 ring file g2 1 true",
        "0",
        "#{\"anchor\": \"front_left\", \"artwork\": \"a1\", \"at\": [25.4, 2], \"turn\": 90}",
        "e-g2.2.0 circle 4.0 false [26.0, 16.0]",
        "[#{\"artwork\": \"a1\"}]",
        "[#{\"artwork\": \"a1\", \"curve\": \"e-g2.2.0\"}, #{\"artwork\": \"a2\"}]",
        "Small",
        "1",
        "error: no artwork has the id or name `none`",
        "error: `size` of a place cannot be changed",
        "error: `ring.step`: not a DXF or SVG file",
        "error: Setup `s1` is not a Sheet: it has no artwork",
        "1",
    ];
    assert_eq!(text.lines().collect::<Vec<_>>(), want);
}

#[test]
fn a_pocket_gets_a_list_of_tools() {
    let src = r#"
let t = fluut.project.setups[0].toolpaths[0];
t.tool = "";
t.passes = #{
    tools: [
        #{ tool: "fluut/starter#flat-12" },
        #{ tool: "shop#flat-6", stepover: "1mm", feed: 900 },
    ],
};
if t.passes.tools.len != 2 || t.passes.tools[1].stepover != 1.0 { throw "list " + t.passes.tools; }
if t.state != "not_calculated" { throw t.state; }
if t.result_summary != () { throw "early"; }
let r = t.calculate();
if r.toolpath != "t1" || r.state != "calculated" { throw "report " + r; }
if r.parts.len != 2 || r.parts[1].toolpath != "t1~2" { throw "parts " + r.parts; }
let sum = r.parts[0].cut_length + r.parts[1].cut_length;
if (sum - r.cut_length).abs() > 0.000001 { throw "length"; }
if t.state != "done" { throw t.state; }
if (t.result_summary.cut_length - sum).abs() > 0.000001 { throw "summary"; }
let left = t.diagnostics.filter(|d| d.code == "cam.pocket_2d.left");
if left.len != 1 { throw "left " + t.diagnostics; }
t.passes.tools = [#{ tool: "fluut/starter#flat-12" }, #{ tool: "shop#flat-6", feed: 900 }];
// The first tool is as it was; the second has another stepover.
if t.state != "stale" { throw t.state; }
"#;
    let (s, _, perm) = open("block", "tool_list");
    let c = Arc::new(Console::new());
    let o = run(src, Some(s), opts(perm, Default::default()), c);
    o.result.unwrap();
    let s = o.session.unwrap();
    let text = write(&s.project);
    let want =
        "tools = [{ tool = \"fluut/starter#flat-12\" }, { tool = \"shop#flat-6\", feed = 900";
    assert!(text.contains(want), "{text}");
}

/// A V-carving gets tools for its flat areas beside its V tool, a border and
/// lines (#146).
#[test]
fn a_v_carving_gets_tools_for_its_flat_areas_and_a_border() {
    let src = r#"
let t = fluut.project.setups[0].toolpaths[0];
t.passes.flat_tools = [#{ tool: "fluut/starter#flat-6", step_down: 2, stepover: "1mm" }];
if t.tool != "shop#v-90" { throw t.tool; }
if t.passes.flat_tools[0].stepover != 1.0 { throw "list " + t.passes.flat_tools; }
t.geometry.border = #{ distance: 8 };
let r = t.calculate();
if r.state != "calculated" { throw "report " + r; }
if r.parts.len != 2 || r.parts[1].toolpath != "t1~2" { throw "parts " + r.parts; }
if t.state != "done" { throw t.state; }
if (t.result_summary.min_z + 2.0).abs() > 0.001 { throw "floor " + t.result_summary; }
t.geometry.border = ();
if t.state != "stale" { throw t.state; }
// The V tool alone is a toolpath that has not been calculated yet.
t.passes.flat_tools = ();
if t.state != "not_calculated" { throw t.state; }
t.passes.lines = "all";
t.passes.line_width = 1;
let r = t.calculate();
if r.state != "calculated" { throw "lines " + r; }
"#;
    let (s, _, perm) = open("vcarve", "v_carving");
    let c = Arc::new(Console::new());
    let o = run(src, Some(s), opts(perm, Default::default()), c);
    o.result.unwrap();
    let text = write(&o.session.unwrap().project);
    assert!(text.contains("= \"all\""), "{text}");
}

/// Shapes are made, changed and placed with the edits of the window (D19 §6,
/// #139).
#[test]
fn shapes_on_a_sheet() {
    let (s, _, perm) = open("plate", "shapes");
    let script = r#"
let p = fluut.project;
let s = p.add_setup(#{ name: "Panel", kind: "sheet", material: "Plywood",
    sheet: #{ width: 200, length: 100, thickness: 6 } });
let a = p.add_artwork(#{ name: "Plate", kind: "rectangle", size: [60, "1in"],
    corner: #{ style: "round", radius: 5 } });
s.place(a, #{ anchor: "front_left", at: [10, 10] });
print(`${a.kind} ${a.size} ${a.corner.style} ${a.corner.radius} ${a.source} ${a.layers}`);
print(a.curves().len);
a.size = [80, 40];
a.corner = #{ style: "chamfer", radius: 2 };
print(`${a.size} ${a.curves().len} ${a.curves()[1].kind}`);
let c = p.add_artwork(#{ kind: "circle", diameter: 20 });
c.diameter = "2in";
print(c.diameter);
let g = p.add_artwork(#{ kind: "polygon", sides: 6, diameter: 30 });
g.sides = 8;
let t = p.add_artwork(#{ kind: "star", points: 5, diameter: 30, inner: 12 });
let l = p.add_artwork(#{ kind: "slot", length: 30, width: 8 });
let e = p.add_artwork(#{ kind: "ellipse", size: [30, 20] });
let w = p.add_artwork(#{ kind: "curves", curve: [#{ id: "c1", path: "M 0 0 L 10 0" }] });
print(`${g.sides} ${t.points} ${t.inner} ${l.length} ${l.width} ${e.size} ${w.curve[0].path}`);
s.place(c);
s.unplace(c);
print(s.artwork.len);
for f in [
    || a.diameter,
    || a.size = [1, 40],
    || c.sides = 5,
    || p.add_artwork(#{ kind: "circle", diameter: 0 }),
    || p.add_artwork(#{ kind: "circle" }),
    || p.add_artwork(#{ kind: "slot", length: 1, width: 8 }),
] {
    try { f.call(); print("no error") } catch (e) { print(`error: ${e}`) }
}
print(a.size);
"#;
    let con = Arc::new(Console::new());
    let o = run(script, Some(s), opts(perm, Default::default()), con.clone());
    let text = con.text();
    assert!(o.result.is_ok(), "{:?}\n{text}", o.result);
    let out: Vec<&str> = text.lines().collect();
    assert_eq!(out[0], "rectangle [60, 25.4] round 5  ", "{out:#?}");
    assert_eq!(out[1], "8");
    assert_eq!(out[2], "[80, 40] 8 line");
    assert_eq!(out[3], "50.8");
    assert_eq!(out[4], "8 5 12 30 8 [30, 20] M 0 0 L 10 0");
    assert_eq!(out[5], "1");
    for (line, says) in out[6..12].iter().zip([
        "no `diameter`",
        "art.shape.corner",
        "no `sides`",
        "art.shape.size",
        "diameter` is missing",
        "art.shape.slot",
    ]) {
        assert!(line.contains(says), "{line}");
    }
    assert_eq!(out[12], "[80, 40]");
}

/// An inlay is made, changed, calculated and taken out by script; a wrong
/// value is an error and changes nothing (#147).
#[test]
fn an_inlay() {
    let (s, _, perm) = open("inlay", "inlay_api");
    let script = r#"
let p = fluut.project;
let i = p.inlay("Star");
print(`${i.id} ${i.kind} ${i.artwork} ${i.tool} ${i.pocket_depth} ${p.inlays.len} ${p.inlay("i1") == i}`);
print(i.pocket);
print(i.plug);
i.glue_gap = "0.02in";
i.plug = #{ at: [5, "1in"], turn: 90 };
print(`${i.glue_gap} ${i.plug.at} ${i.plug.turn} ${i.plug.setup}`);
i.clear_tools = [];
print(i.clear_tools);
print(i.state);
let r = i.calculate();
print(`${r.state} ${i.state} ${i.diagnostics.len == r.diagnostics.len}`);
let n = p.add_inlay(#{ artwork: "Star", tool: i.tool, pocket_depth: 3,
    pocket: p.setup("Contrast"), plug: #{} });
print(`${n.id} ${n.glue_gap} ${n.surface_gap} ${n.border} ${n.pocket.setup} ${n.plug.setup == ()}`);
for f in [
    || p.add_inlay(#{ id: "x" }),
    || p.add_inlay(#{ artwork: "none" }),
    || p.add_inlay(#{ artwork: "Star", tool: i.tool, pocket_depth: -1 }),
    || p.add_inlay(#{ artwork: "Star", depth: 3 }),
    || p.inlay("none"),
    || i.pocket_depth = "deep",
    || i.kind = "straight",
] {
    try { f.call(); print("no error") } catch (e) { print(`error: ${e}`) }
}
// Its pocket is cut, and the missing plug is told.
let codes = n.calculate().diagnostics.map(|d| d.code);
print(codes.contains("inlay.half.missing"));
n.remove();
print(`${p.inlays.len} ${i.pocket_depth}`);
try { n.calculate(); } catch (e) { print(e) }
"#;
    let con = Arc::new(Console::new());
    let o = run(script, Some(s), opts(perm, Default::default()), con.clone());
    let text = con.text();
    assert!(o.result.is_ok(), "{:?}\n{text}", o.result);
    let out: Vec<&str> = text.lines().collect();
    let want = [
        "i1 v a1 fluut/starter#vbit-60 5 1 true",
        "#{\"enabled\": true, \"setup\": \"s1\"}",
        "#{\"after\": \"t1\", \"anchor\": \"centre\", \"at\": [0, 0], \"enabled\": true, \
         \"setup\": \"s2\", \"turn\": 0}",
        "0.508 [5, 25.4] 90 s2",
        "",
        "not_calculated",
        "calculated done true",
        "i2 0.5 1.0 10 s2 true",
        "error: an inlay gets its own `id`; leave the key out",
        "error: no artwork has the id or name `none`",
        "error: the depth of the pocket must be above 0, not -1",
        "error: `inlay[0].depth` is not known",
        "error: no inlay has the id or name `none`",
        "error: `pocket_depth`: expected a number",
    ];
    assert_eq!(out[..want.len()], want, "{text}");
    let rest = &out[want.len()..];
    assert!(rest[0].contains("No writable property 'kind'"), "{text}");
    let end = ["true", "1 5", "inlay `i2` is no longer in the project"];
    assert_eq!(rest[1..], end, "{text}");
}

/// A new project knows the machines of the user folder, as an opened one
/// does.
#[test]
fn a_new_project_can_be_on_a_machine_of_the_user_folder() {
    let user = tmp("new_project_user");
    std::fs::create_dir_all(user.join("machines")).unwrap();
    std::fs::write(
        user.join("machines/shop.machine.toml"),
        "format = \"fluut.machine/1\"\nid = \"user/shop\"\nversion = \"1.0\"\n\
         extends = \"fluut/generic-3axis-router@1\"\n",
    )
    .unwrap();
    let c = Arc::new(Console::new());
    let mut o = opts(Default::default(), Default::default());
    o.open.user_dir = Some(user);
    let src = "print(fluut.new_project(\"mm\", \"user/shop@1\").machine);";
    let o = run(src, None, o, c.clone());
    ok(&o, &c);
    assert_eq!(c.lines()[0].1, "user/shop@1");
}
