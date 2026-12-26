// SPDX-License-Identifier: MIT OR Apache-2.0

//! Artwork and its places in the project file (D19 §3.3, §3.6, #137):
//! reading and writing, what is refused, the edits, and the picks.

use fluut_model::document::Document;
use fluut_model::edit::{ArtworkEdit, Edit, apply};
use fluut_model::picks::picks;
use fluut_model::project::{Artwork, ArtworkKind, Corner, Placed, Project, SheetAt, read, write};
use fluut_model::setup::resolve_setup;
use fluut_model::{Num, Sel};
use proptest::prelude::*;

const HEAD: &str = "format  = \"fluut.project/1.5\"\nname    = \"P\"\nunits   = \"mm\"\n\
                    machine = \"fluut/generic-3axis-router@1\"\n";

const DRAWN: &str = r#"
[[geometry]]
id   = "g1"
path = "border.svg"
kind = "svg"

[[artwork]]
id     = "a1"
name   = "Border"
kind   = "file"
source = "g1"

[[artwork]]
id     = "a2"
name   = "Leaves"
kind   = "file"
source = "g1"
layers = ["Leaves", "Cut \"out\""]
"#;

const SHEET: &str = r#"
[[setup]]
id    = "s1"
name  = "Front"
kind  = "sheet"
sheet = { width = 600, length = 400, thickness = 12 }

  [[setup.artwork]]
  artwork = "a2"
  anchor  = "centre"
  at      = [0, 25]

  [[setup.artwork]]
  artwork = "a1"
  anchor  = "back_right"
  at      = [-10.5, 0.1]
  turn    = 30
  scale   = [2, 0.5]
  mirror  = true
  locked  = true
  hidden  = true

  [[setup.toolpath]]
  id   = "t1"
  name = "Cut"
  type = "contour_2d"
  tool = "shop/flat"

    [setup.toolpath.geometry]
    drive_curves = [{ artwork = "a2" }, { artwork = "a1", curve = "e-g1.1.17" }]
"#;

fn file() -> String {
    format!("{HEAD}{DRAWN}{SHEET}")
}

fn project() -> Project {
    let l = read(&file()).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

/// What the reader says to the file with `old` replaced by `new`.
fn refused(old: &str, new: &str) -> String {
    let f = file();
    assert!(f.contains(old), "{old}");
    read(&f.replacen(old, new, 1)).unwrap_err().0
}

fn edit(p: &Project, e: ArtworkEdit) -> Result<Project, String> {
    apply(p, &Edit::Artwork(e)).map(|x| x.0).map_err(|e| e.0)
}

#[test]
fn artwork_reads_and_writes_as_it_is() {
    let p = project();
    assert_eq!(write(&p), file());
    assert_eq!(
        p.artwork("a2").unwrap(),
        &Artwork {
            id: "a2".into(),
            name: "Leaves".into(),
            kind: ArtworkKind::File {
                source: "g1".into(),
                layers: Some(vec!["Leaves".into(), "Cut \"out\"".into()]),
            },
        }
    );
    let s = p.setup("s1").unwrap();
    assert_eq!(
        s.artwork[0],
        Placed {
            at: [Num::int(0), Num::int(25)],
            ..Placed::new("a2")
        }
    );
    assert_eq!(
        s.placed("a1").unwrap().anchor,
        SheetAt::Corner(Corner::BackRight)
    );
    assert!(resolve_setup(&p, "s1").unwrap().diagnostics.is_empty());
}

#[test]
fn a_project_with_only_artwork_has_the_new_version() {
    let mut p = project();
    p.setups.clear();
    assert!(write(&p).starts_with("format  = \"fluut.project/1.5\""));
    p.artwork.clear();
    assert!(write(&p).starts_with("format  = \"fluut.project/1\""));
}

#[test]
fn what_is_wrong_is_named() {
    for (old, new, says) in [
        ("kind   = \"file\"", "kind = \"blob\"", "`artwork[0].kind`"),
        ("source = \"g1\"\n", "", "`artwork[0].source` is missing"),
        (
            "layers = [\"Leaves\", \"Cut \\\"out\\\"\"]",
            "layers = []",
            "names no layer",
        ),
        (
            "anchor  = \"centre\"",
            "anchor = \"middle\"",
            "`setup[0].artwork[0].anchor`",
        ),
        (
            "  anchor  = \"centre\"\n",
            "",
            "`setup[0].artwork[0].anchor` is missing",
        ),
        ("at      = [0, 25]", "at = [0, 25, 0]", "expected [x, y]"),
        ("  at      = [0, 25]\n", "", "`setup[0].artwork[0].at`"),
        ("scale   = [2, 0.5]", "scale = [2, 0]", "more than 0"),
        ("scale   = [2, 0.5]", "scale = [-2, 1]", "more than 0"),
        // A place that is not read would cut in another place.
        (
            "turn    = 30",
            "trun = 30",
            "`setup[0].artwork[1].trun` is not known",
        ),
        (
            "artwork = \"a1\"\n  anchor",
            "artwork = \"a2\"\n  anchor",
            "twice",
        ),
        ("id     = \"a2\"", "id = \"a/2\"", "`/`"),
        ("id     = \"a2\"", "id = \"g1\"", "used twice"),
        ("id   = \"g1\"", "id = \"g/1\"", "`/`"),
        // The two ways to name a curve do not mix.
        (
            "{ artwork = \"a2\" }",
            "{ edge = \"a2/e-g1.1.1\" }",
            "{ artwork",
        ),
        (
            "{ artwork = \"a2\" }",
            "{ artwork = \"a2/e-g1.1.1\" }",
            "curve",
        ),
        (
            "{ artwork = \"a2\" }",
            "{ curve = \"e-g1.1.1\" }",
            "artwork",
        ),
        (
            "{ artwork = \"a2\" }",
            "{ artwork = \"a2\", edge = \"e-g1.1.1\" }",
            "each item",
        ),
        (
            "{ artwork = \"a2\" }",
            "{ artwork = \"a2\", curve = \"b-g1.1\" }",
            "curve",
        ),
        (
            "{ artwork = \"a2\" }",
            "{ artwork = \"a2\", name = \"x\" }",
            "name",
        ),
    ] {
        let got = refused(old, new);
        assert!(got.contains(says), "{new}: {got}");
    }
}

#[test]
fn only_a_sheet_has_artwork() {
    let f = file()
        .replace("kind  = \"sheet\"\n", "kind = \"three_axis\"\n")
        .replace(
            "sheet = { width = 600, length = 400, thickness = 12 }\n",
            "",
        );
    let p = read(&f).unwrap().project;
    let d = resolve_setup(&p, "s1").unwrap().diagnostics;
    let d = d.iter().find(|d| d.code == "setup.sheet.only").unwrap();
    assert!(d.is_error() && d.message.contains("artwork"), "{d:?}");
}

/// A Sheet based on another has its own artwork, as it has its own
/// toolpaths.
#[test]
fn artwork_is_not_inherited() {
    let f = format!("{}\n[[setup]]\nid = \"s2\"\nbased_on = \"s1\"\n", file());
    let p = read(&f).unwrap().project;
    assert!(p.setup("s2").unwrap().artwork.is_empty());
    assert!(resolve_setup(&p, "s2").unwrap().diagnostics.is_empty());
}

#[test]
fn a_pick_names_the_artwork_and_the_curve() {
    let p = project();
    let (_, t) = p.toolpath("t1").unwrap();
    let sels: Vec<Sel> = t.params.selections().into_iter().map(|x| x.1).collect();
    assert_eq!(
        sels,
        [
            Sel::artwork("a2", None),
            Sel::artwork("a1", Some("e-g1.1.17"))
        ]
    );
    assert_eq!(sels[1].in_artwork(), Some(("a1", Some("e-g1.1.17"))));
    assert_eq!(sels[0].in_artwork(), Some(("a2", None)));
    assert_eq!(Sel::Edge("e-1.1".into()).in_artwork(), None);
    let ids: Vec<String> = picks(&p).into_iter().map(|k| k.id).collect();
    assert_eq!(ids, ["a2", "a1/e-g1.1.17"]);
}

#[test]
fn edits_change_one_thing_and_undo_brings_it_back() {
    let before = project();
    let set = |key: &str, value: Option<&str>| ArtworkEdit::SetPlace {
        setup: "s1".into(),
        artwork: "a1".into(),
        key: key.into(),
        value: value.map(str::to_owned),
    };
    let mut doc = Document::new(before.clone());
    for e in [
        set("at", Some("[1, 2.5]")),
        set("turn", None),
        set("scale", Some("[3, 3]")),
        set("mirror", Some("false")),
        set("hidden", None),
        ArtworkEdit::MovePlace {
            setup: "s1".into(),
            artwork: "a1".into(),
            to: 0,
        },
        ArtworkEdit::Set {
            artwork: "a1".into(),
            key: "name".into(),
            value: Some("\"Edge\"".into()),
        },
        ArtworkEdit::Set {
            artwork: "a2".into(),
            key: "layers".into(),
            value: None,
        },
    ] {
        doc.apply(Edit::Artwork(e)).unwrap();
    }
    let p = doc.project();
    let s = p.setup("s1").unwrap();
    assert_eq!(s.artwork[0].artwork, "a1");
    let x = s.placed("a1").unwrap();
    assert_eq!(x.at, [Num::int(1), Num::float(2.5)]);
    assert_eq!((x.turn, x.scale), (Num::int(0), [Num::int(3); 2]));
    assert_eq!((x.mirror, x.locked, x.hidden), (false, true, false));
    assert_eq!(p.artwork("a1").unwrap().name, "Edge");
    assert_eq!(read(&write(p)).unwrap().project, *p);
    while doc.undo().is_some() {}
    assert_eq!(*doc.project(), before);
}

#[test]
fn an_edit_that_makes_no_sense_is_refused() {
    let p = project();
    let place = |setup: &str, x: &Placed| ArtworkEdit::place(setup, None, x);
    let set = |artwork: &str, key: &str, value: Option<&str>| ArtworkEdit::SetPlace {
        setup: "s1".into(),
        artwork: artwork.into(),
        key: key.into(),
        value: value.map(str::to_owned),
    };
    for (e, says) in [
        (place("s1", &Placed::new("a1")), "twice"),
        (
            place("s1", &Placed::new("a9")),
            "`a9` is not in the project",
        ),
        (
            place("s9", &Placed::new("a1")),
            "`s9` is not in the project",
        ),
        (set("a9", "turn", Some("1")), "not on this Sheet"),
        (set("a1", "at", None), "`at`"),
        (set("a1", "scale", Some("[0, 1]")), "more than 0"),
        (set("a1", "artwork", Some("\"a2\"")), "`artwork`"),
        (
            ArtworkEdit::Set {
                artwork: "a1".into(),
                key: "id".into(),
                value: Some("\"a3\"".into()),
            },
            "`id`",
        ),
        (ArtworkEdit::Remove("a9".into()), "`a9`"),
    ] {
        let got = edit(&p, e.clone()).unwrap_err();
        assert!(got.contains(says), "{e:?}: {got}");
    }
}

/// The toolpaths stay, with their picks: they have an error until the user
/// says what they are to cut (D19 §3.7).
#[test]
fn artwork_that_goes_leaves_the_toolpaths_that_pick_it() {
    let p = project();
    let q = edit(&p, ArtworkEdit::Remove("a2".into())).unwrap();
    assert!(q.artwork("a2").is_none());
    assert!(q.setup("s1").unwrap().placed("a2").is_none());
    assert_eq!(picks(&q), picks(&p));
    let q = edit(
        &p,
        ArtworkEdit::Unplace {
            setup: "s1".into(),
            artwork: "a2".into(),
        },
    )
    .unwrap();
    assert!(q.artwork("a2").is_some());
    assert!(q.setup("s1").unwrap().placed("a2").is_none());
    assert_eq!(picks(&q), picks(&p));
    assert_eq!(read(&write(&q)).unwrap().project, q);
}

fn num() -> impl Strategy<Value = Num> {
    prop_oneof![
        (-9999i64..9999).prop_map(Num::int),
        (-1e4..1e4f64).prop_map(Num::float),
    ]
}

proptest! {
    #[test]
    fn any_place_comes_back_the_same(
        (x, y, turn) in (num(), num(), num()),
        (sx, sy) in (0.001..100.0f64, 1i64..50),
        anchor in 0..9usize,
        (mirror, locked, hidden) in any::<(bool, bool, bool)>(),
    ) {
        let mut p = project();
        let x = Placed {
            artwork: "a1".into(),
            anchor: SheetAt::ALL[anchor],
            at: [x, y],
            turn,
            scale: [Num::float(sx), Num::int(sy)],
            mirror,
            locked,
            hidden,
        };
        p.setup_mut("s1").unwrap().artwork = vec![x.clone()];
        let q = read(&write(&p)).unwrap();
        prop_assert!(q.warnings.is_empty());
        prop_assert_eq!(&q.project, &p);
        // The same through the edit that places it.
        p.setup_mut("s1").unwrap().artwork.clear();
        let q2 = edit(&p, ArtworkEdit::place("s1", None, &x)).unwrap();
        prop_assert_eq!(q2, q.project);
    }
}
