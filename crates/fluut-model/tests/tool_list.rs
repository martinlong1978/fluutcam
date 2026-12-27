// SPDX-License-Identifier: MIT OR Apache-2.0

//! A pocket with a list of tools (#144, D19 §4.2, §4.3): the file, the edits
//! and the rules.

use fluut_model::Diagnostic;
use fluut_model::edit::{Edit, apply};
use fluut_model::params::PValue;
use fluut_model::project::{Project, read, write};
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_model::validate::{ValidateCx, validate};
use proptest::prelude::*;

const TOOLS: &str = "[{ tool = \"shop#a\" }, { tool = \"shop#b\", spindle_rpm = 9000, \
                     feed = 700.5, step_down = 1, stepover = 1.2 }]";

fn text(tool: &str, passes: &str) -> String {
    format!(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\n[[setup]]\nid = \"s1\"\nname = \"Top\"\n\
         \n  [[setup.toolpath]]\n  id = \"t1\"\n  name = \"Pocket\"\n  type = \"pocket_2d\"\n{tool}\
         \n    [setup.toolpath.passes]\n{passes}"
    )
}

fn project(tool: &str, passes: &str) -> Project {
    let l = read(&text(tool, passes)).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

fn tool(d: f64) -> Tool {
    let src = format!(
        "format = \"fluut.tools/1\"\nid = \"shop\"\n[[tool]]\nid = \"a\"\nshape = \"flat\"\n\
         diameter = {d}\nnumber = 3\n[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\n\
         feed = 2000\nplunge = 500\nstepover = 1\nstep_down = 1\n"
    );
    ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
}

fn found(p: &Project, tool: Option<&Tool>) -> Vec<Diagnostic> {
    let cx = ValidateCx {
        material: Some("MDF"),
        ..ValidateCx::new(tool)
    };
    validate(p.toolpath("t1").unwrap().1, &cx)
}

fn codes(p: &Project, tool: Option<&Tool>) -> Vec<String> {
    found(p, tool).into_iter().map(|d| d.code).collect()
}

#[test]
fn a_list_is_read_and_written_without_a_change() {
    let p = project(
        "",
        &format!(
            "    tools          = {TOOLS}\n    pocket_order   = \"shortest\"\n    \
             wall_allowance = 0.2\n    wall_pass      = \"last\"\n"
        ),
    );
    let t = p.toolpath("t1").unwrap().1;
    let list = t.tool_list().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].get("tool"), Some(&PValue::Enum("shop#a".into())));
    assert_eq!(list[1].get("stepover").and_then(PValue::num), Some(1.2));
    let out = write(&p);
    assert!(out.contains(TOOLS), "{out}");
    let again = read(&out).unwrap().project;
    assert_eq!(again, p);
    assert_eq!(write(&again), out);
}

#[test]
fn a_wrong_list_is_named() {
    for (v, want) in [
        (
            "[{ tool = \"a\", plunge = 3 }]",
            "unknown key `passes.tools[1].plunge`",
        ),
        ("[{ tool = \"a\" }, { tool = 3 }]", "passes.tools[2].tool"),
        (
            "[{ tool = \"a\", stepover = \"x\" }]",
            "passes.tools[1].stepover",
        ),
        ("[\"a\"]", "expected a list of { tool = "),
        ("\"a\"", "expected a list of { tool = "),
    ] {
        let e = read(&text("", &format!("    tools = {v}\n"))).unwrap_err();
        assert!(e.0.contains(want), "{v}: {e}");
    }
    // Only a pocket has it.
    let e = read(&text("", "    tools = []\n").replace("pocket_2d", "face")).unwrap_err();
    assert!(e.0.contains("not used by this toolpath type"), "{e}");
}

#[test]
fn an_edit_sets_and_clears_the_list() {
    let p = project("", "");
    let set = |p: &Project, v: Option<&str>| {
        let e = Edit::set_toolpath_field("t1", "passes.tools", v);
        apply(p, &e).unwrap().0
    };
    let q = set(&p, Some(TOOLS));
    assert_eq!(q.toolpath("t1").unwrap().1.tool_list().unwrap().len(), 2);
    assert_eq!(set(&q, None), p);
    // A copy keeps the list, and a copy of a type without one does not.
    for (ty, kept) in [("pocket_2d", true), ("face", false)] {
        let e = Edit::DuplicateAs {
            toolpath: "t1".into(),
            new_id: "t2".into(),
            new_type: ty.into(),
        };
        let r = apply(&q, &e).unwrap().0;
        assert_eq!(r.toolpath("t2").unwrap().1.tool_list().is_some(), kept);
    }
}

#[test]
fn no_id_may_look_like_a_part_of_a_list() {
    let p = text("  tool = \"shop#a\"\n", "");
    let e = read(&p.replace("\"t1\"", "\"t1~2\"")).unwrap_err();
    assert!(e.0.contains("id `t1~2` may not have a `~` in it"), "{e}");
    let e = Edit::DuplicateAs {
        toolpath: "t1".into(),
        new_id: "t1~1".into(),
        new_type: "pocket_2d".into(),
    };
    assert!(apply(&project("  tool = \"shop#a\"\n", ""), &e).is_err());
}

#[test]
fn the_rules_of_a_list() {
    assert_eq!(
        codes(&project("", "    tools = []\n"), None),
        ["param.tools.empty"]
    );
    let good = format!("    tools = {TOOLS}\n");
    assert!(codes(&project("", &good), None).is_empty());
    let both = project("  tool = \"shop#a\"\n", &good);
    assert_eq!(codes(&both, Some(&tool(6.0))), ["param.tools.single"]);
    // A value for one tool must not go to all of them.
    for f in ["stepover", "step_down"] {
        let p = project("", &format!("{good}    {f} = 1.0\n"));
        let d = found(&p, None);
        assert_eq!(d.len(), 1, "{d:?}");
        assert_eq!(d[0].code, "param.tools.value");
        assert_eq!(d[0].field.as_deref(), Some(format!("passes.{f}").as_str()));
    }
    for v in ["spindle_rpm = 100", "feed = { cut = 5.0, plunge = 3.0 }"] {
        let t = text("", &good).replace(
            "\n    [setup.toolpath.passes]",
            &format!("\n    [setup.toolpath.tool_params]\n    {v}\n\n    [setup.toolpath.passes]"),
        );
        let p = read(&t).unwrap().project;
        assert!(
            codes(&p, None).iter().all(|c| c == "param.tools.value"),
            "{v}: {:?}",
            codes(&p, None)
        );
        assert!(!codes(&p, None).is_empty(), "{v}");
    }
}

#[test]
fn the_rules_of_the_wall() {
    let with = |passes: &str| codes(&project("  tool = \"shop#a\"\n", passes), Some(&tool(6.0)));
    let clean = with("    wall_allowance = 0.2\n");
    let clean: Vec<_> = clean.iter().filter(|c| c.contains("wall")).collect();
    assert!(clean.is_empty(), "{clean:?}");
    let has = |v: Vec<String>, c: &str| assert!(v.iter().any(|x| x == c), "{c}: {v:?}");
    // A pass along the wall takes no more than the tool is wide to its middle.
    has(
        with("    wall_allowance = -0.1\n"),
        "param.pocket_2d.wall_allowance.range",
    );
    has(
        with("    wall_allowance = 3.1\n"),
        "param.pocket_2d.wall_allowance.range",
    );
    // The outermost ring is the pass along the wall.
    has(
        with("    wall_pass = \"none\"\n"),
        "param.pocket_2d.wall_pass.offset",
    );
    for ok in [
        "    wall_pass = \"none\"\n    pattern = \"raster\"\n",
        "    wall_pass = \"none\"\n    wall_allowance = 0.2\n",
        "    wall_pass = \"first\"\n",
    ] {
        let v = with(ok);
        assert!(!v.iter().any(|c| c.contains("wall")), "{ok}: {v:?}");
    }
}

fn number() -> impl Strategy<Value = String> {
    prop_oneof![
        (0i64..100_000).prop_map(|i| i.to_string()),
        (0.0f64..1e5).prop_map(|x| format!("{x:?}")),
    ]
}

fn entry() -> impl Strategy<Value = String> {
    let field = || prop::option::of(number());
    ("[ -~äø]{0,12}", field(), field(), field(), field()).prop_map(|(t, a, b, c, d)| {
        let mut v = vec![format!("tool = {}", toml::Value::String(t))];
        for (k, x) in [
            ("spindle_rpm", a),
            ("feed", b),
            ("step_down", c),
            ("stepover", d),
        ] {
            v.extend(x.map(|x| format!("{k} = {x}")));
        }
        format!("{{ {} }}", v.join(", "))
    })
}

proptest! {
    #[test]
    fn any_list_comes_back_the_same(
        list in prop::collection::vec(entry(), 0..6),
        allowance in prop::option::of(number()),
        wall in prop::option::of(prop_oneof![Just("first"), Just("last"), Just("none")]),
        order in prop::option::of(prop_oneof![Just("selection"), Just("shortest")]),
    ) {
        let mut passes = format!("    tools = [{}]\n", list.join(", "));
        for (k, v) in [
            ("wall_allowance", allowance),
            ("wall_pass", wall.map(|w| format!("\"{w}\""))),
            ("pocket_order", order.map(|w| format!("\"{w}\""))),
        ] {
            if let Some(v) = v {
                passes.push_str(&format!("    {k} = {v}\n"));
            }
        }
        let p = project("", &passes);
        prop_assert_eq!(p.toolpath("t1").unwrap().1.tool_list().unwrap().len(), list.len());
        let out = write(&p);
        let again = read(&out).unwrap();
        prop_assert!(again.warnings.is_empty());
        prop_assert_eq!(&again.project, &p);
        prop_assert_eq!(write(&again.project), out);
        // As one field, too.
        let t = p.toolpath("t1").unwrap().1;
        let v = t.params.field_toml("passes.tools").unwrap();
        let e = Edit::set_toolpath_field("t1", "passes.tools", Some(&v));
        prop_assert_eq!(&apply(&p, &e).unwrap().0, &p);
    }
}
