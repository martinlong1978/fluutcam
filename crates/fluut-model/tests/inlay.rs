// SPDX-License-Identifier: MIT OR Apache-2.0

//! Inlays in the project file (D19 §3.9, #147): reading and writing, what is
//! refused, the order of the rows, and the edits.

use fluut_model::document::Document;
use fluut_model::edit::{Edit, InlayEdit, apply};
use fluut_model::project::{Half, Project, Row, read, rows, write};

const FILE: &str = r#"format  = "fluut.project/1.5"
name    = "P"
units   = "mm"
machine = "fluut/generic-3axis-router@1"

[[inlay]]
id           = "i1"
name         = "Star"
kind         = "v"
artwork      = "a6"
tool         = "user/bits#v-60"
pocket_depth = 5
glue_gap     = 0.5
surface_gap  = 1.0
border       = 8
clear_tools  = ["user/bits#flat-6", { tool = "user/bits#flat-3", stepover = 1.2 }]
pocket       = { setup = "s1", after = "t1" }
plug         = { setup = "s2", enabled = false, anchor = "centre", at = [0, 12.5], turn = 90 }

[[setup]]
id   = "s1"
name = "Lid"
kind = "sheet"

  [[setup.toolpath]]
  id   = "t1"
  name = "A"
  type = "contour_2d"

  [[setup.toolpath]]
  id   = "t2"
  name = "B"
  type = "contour_2d"

[[setup]]
id   = "s2"
name = "Plugs"
kind = "sheet"
"#;

fn project() -> Project {
    let l = read(FILE).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

fn order(p: &Project, setup: &str) -> Vec<String> {
    rows(p, setup).iter().map(Row::id).collect()
}

fn refused(old: &str, new: &str) -> String {
    assert!(FILE.contains(old), "{old}");
    read(&FILE.replacen(old, new, 1)).unwrap_err().0
}

#[test]
fn an_inlay_comes_back_byte_for_byte() {
    assert_eq!(write(&project()), FILE);
}

#[test]
fn what_is_not_understood_is_refused() {
    let m = refused("border       = 8", "borders = 8");
    assert_eq!(m, "`inlay[0].borders` is not known");
    let m = refused("turn = 90", "turns = 90");
    assert_eq!(m, "`inlay[0].plug.turns` is not known");
    let m = refused("setup = \"s1\", after", "setup = \"s1\", turn = 9, after");
    assert!(
        m.contains("the pocket lies where its artwork is placed"),
        "{m}"
    );
    let m = refused("setup = \"s1\"", "setup = \"s9\"");
    assert!(m.contains("Setup `s9`, which is not in the project"), "{m}");
    let m = refused("after = \"t1\"", "after = \"t9\"");
    assert!(m.contains("comes after `t9`"), "{m}");
    let m = refused("after = \"t1\"", "after = \"i1~pocket\"");
    assert!(m.contains("comes after itself"), "{m}");
    let m = refused("kind         = \"v\"", "kind = \"straight\"");
    assert!(m.contains("is not one of v"), "{m}");
}

/// The halves stay between the toolpaths where they are, whatever happens to
/// these, and each edit is undone in one step.
#[test]
fn edits_keep_the_order_and_undo_in_one_step() {
    let mv = |row: &str, to| {
        Edit::Inlay(InlayEdit::MoveRow {
            setup: "s1".into(),
            row: row.into(),
            to,
        })
    };
    let half = |h, k: &str, v: Option<&str>| Edit::Inlay(InlayEdit::set_half("i1", h, k, v));
    let steps: [(Edit, &[&str]); 9] = [
        (Edit::RemoveToolpath("t1".into()), &["i1~pocket", "t2"]),
        (mv("i1~pocket", 2), &["t1", "t2", "i1~pocket"]),
        (mv("i1~pocket", 0), &["i1~pocket", "t1", "t2"]),
        (mv("t2", 0), &["t2", "t1", "i1~pocket"]),
        (
            Edit::MoveToolpath {
                id: "t1".into(),
                setup: "s1".into(),
                to: 1,
            },
            &["i1~pocket", "t2", "t1"],
        ),
        (
            half(Half::Plug, "setup", Some("\"s1\"")),
            &["t1", "i1~pocket", "t2", "i1~plug"],
        ),
        (half(Half::Pocket, "setup", None), &["t1", "t2"]),
        (Edit::Inlay(InlayEdit::Remove("i1".into())), &["t1", "t2"]),
        (Edit::RemoveSetup("s1".into()), &[]),
    ];
    for (edit, want) in steps {
        let p = project();
        let (q, _) = apply(&p, &edit).unwrap();
        assert_eq!(order(&q, "s1"), want, "{edit:?}");
        assert_eq!(read(&write(&q)).unwrap().project, q, "{edit:?}");
        let mut d = Document::new(p.clone());
        d.apply(edit).unwrap();
        d.undo().unwrap();
        assert_eq!(write(d.project()), write(&p));
    }
}

#[test]
fn settings_change_and_go_back() {
    let p = project();
    let set = |k: &str, v: Option<&str>| {
        apply(&p, &Edit::Inlay(InlayEdit::set("i1", k, v))).map(|x| x.0.inlays[0].clone())
    };
    assert_eq!(set("glue_gap", Some("0.7")).unwrap().glue_gap.v, 0.7);
    assert_eq!(set("glue_gap", None).unwrap().glue_gap.v, 0.5);
    assert_eq!(set("pocket_depth", None).unwrap().pocket_depth, None);
    assert!(set("id", Some("\"i2\"")).is_err());
    assert!(set("clear_tools", Some("[{ tool = \"x\", depth = 3 }]")).is_err());
    let off = Edit::Inlay(InlayEdit::set_half(
        "i1",
        Half::Pocket,
        "enabled",
        Some("false"),
    ));
    assert!(!apply(&p, &off).unwrap().0.inlays[0].pocket.enabled);
    // A new one gets the last rows.
    let mut i = p.inlays[0].clone();
    i.id = "i2".into();
    i.pocket.after = None;
    i.plug.setup = Some("s1".into());
    let (q, _) = apply(&p, &Edit::Inlay(InlayEdit::add(None, &i))).unwrap();
    let want = ["t1", "i1~pocket", "t2", "i2~pocket", "i2~plug"];
    assert_eq!(order(&q, "s1"), want);
}
