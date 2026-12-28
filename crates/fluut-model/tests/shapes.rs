// SPDX-License-Identifier: MIT OR Apache-2.0

//! Shapes in the project file (D19 §3.3, #139): reading and writing, what is
//! refused, and the edits.

use fluut_model::Num;
use fluut_model::edit::{ArtworkEdit, Edit, apply};
use fluut_model::project::{ArtworkKind, CornerStyle, Project, read, write};

const HEAD: &str = "format  = \"fluut.project/1.5\"\nname    = \"P\"\nunits   = \"mm\"\n\
                    machine = \"fluut/generic-3axis-router@1\"\n";

const SHAPES: &str = r##"
[[artwork]]
id     = "a1"
name   = "Plate"
kind   = "rectangle"
size   = [200, 80.5]
corner = { style = "round", radius = 8 }

[[artwork]]
id   = "a2"
kind = "rectangle"
size = [10, 20]

[[artwork]]
id       = "a3"
kind     = "circle"
diameter = 12.5

[[artwork]]
id   = "a4"
kind = "ellipse"
size = [30, 20]

[[artwork]]
id       = "a5"
kind     = "polygon"
sides    = 6
diameter = 40

[[artwork]]
id       = "a6"
kind     = "star"
points   = 5
diameter = 40
inner    = 16

[[artwork]]
id     = "a7"
kind   = "slot"
length = 40
width  = 8

[[artwork]]
id   = "a8"
name = "Leaf"
kind = "curves"
from = "a1"

  [[artwork.curve]]
  id    = "c1"
  layer = "Leaves"
  color = "#2b6e3f"
  path  = "M 0 0 L 40 0 A 45 5 90 L 45 30 Z"

  [[artwork.curve]]
  id   = "c2"
  path = "M 0 0 L 0.1 0.30000000000000004"
"##;

fn file() -> String {
    format!("{HEAD}{SHAPES}")
}

fn project() -> Project {
    let l = read(&file()).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

fn refused(old: &str, new: &str) -> String {
    let f = file();
    assert!(f.contains(old), "{old}");
    read(&f.replacen(old, new, 1)).unwrap_err().0
}

#[test]
fn shapes_read_and_write_as_they_are() {
    let p = project();
    assert_eq!(write(&p), file());
    let ArtworkKind::Rectangle { size, corner } = &p.artwork("a1").unwrap().kind else {
        panic!("not a rectangle");
    };
    assert_eq!(*size, [Num::int(200), Num::float(80.5)]);
    assert_eq!(corner.style, CornerStyle::Round);
    assert_eq!(corner.radius, Num::int(8));
    assert_eq!(p.artwork("a1").unwrap().source(), None);
}

#[test]
fn sizes_that_are_not_possible_are_named() {
    for (old, new, says) in [
        ("size   = [200, 80.5]", "size = [0, 80]", "art.shape.size"),
        ("size   = [200, 80.5]", "size = [200, -1]", "art.shape.size"),
        (
            "size   = [200, 80.5]",
            "size = [200, 2e7]",
            "art.shape.size",
        ),
        ("radius = 8 }", "radius = 40.3 }", "art.shape.corner"),
        ("radius = 8 }", "radius = 0 }", "art.shape.corner"),
        ("radius = 8 }", "radius = -1 }", "art.shape.corner"),
        ("style = \"round\"", "style = \"wavy\"", "corner.style"),
        ("diameter = 12.5", "diameter = 0", "art.shape.size"),
        ("size = [30, 20]", "size = [30, 0]", "art.shape.size"),
        ("sides    = 6", "sides = 2", "art.shape.points"),
        ("sides    = 6", "sides = 6.5", "art.shape.points"),
        ("sides    = 6", "sides = 1000", "art.shape.points"),
        ("points   = 5", "points = 2", "art.shape.points"),
        ("inner    = 16", "inner = 40", "art.shape.inner"),
        ("inner    = 16", "inner = 50", "art.shape.inner"),
        ("inner    = 16", "inner = 0", "art.shape.size"),
        ("length = 40", "length = 7", "art.shape.slot"),
        ("width  = 8", "width = 0", "art.shape.size"),
        ("diameter = 12.5\n", "", "`artwork[2].diameter` is missing"),
        (
            "diameter = 12.5",
            "diameter = 12.5\nsides = 5",
            "`artwork[2].sides`",
        ),
        ("diameter = 12.5", "diamter = 12.5", "`artwork[2].diamter`"),
        ("id    = \"c1\"", "id = \"c2\"", "art.shape.path"),
        ("id    = \"c1\"", "id = \"c.1\"", "art.shape.path"),
        ("A 45 5 90", "A 45 5 0", "art.shape.path"),
        ("A 45 5 90", "Q 1 1 45 5", "art.shape.path"),
        (
            "path  = \"M 0 0 L 40 0",
            "path = \"M 0 0 L 0 0",
            "art.shape.path",
        ),
        (
            "path  = \"M 0 0 L 40 0",
            "path = \"M 0 0 M 40 0",
            "art.shape.path",
        ),
    ] {
        let got = refused(old, new);
        assert!(got.contains(says), "{new}: {got}");
    }
}

fn set(p: &Project, id: &str, key: &str, value: Option<&str>) -> Result<Project, String> {
    let e = Edit::Artwork(ArtworkEdit::Set {
        artwork: id.into(),
        key: key.into(),
        value: value.map(str::to_owned),
    });
    apply(p, &e).map(|x| x.0).map_err(|e| e.0)
}

#[test]
fn an_edit_changes_a_setting_and_refuses_what_is_not_possible() {
    let p = project();
    let q = set(&p, "a1", "size", Some("[50, 30]")).unwrap();
    assert!(write(&q).contains("size   = [50, 30]"));
    let q = set(
        &p,
        "a1",
        "corner",
        Some("{ style = \"cut_in\", radius = 3 }"),
    )
    .unwrap();
    assert!(write(&q).contains("style = \"cut_in\", radius = 3"));
    let q = set(&p, "a1", "corner", None).unwrap();
    assert!(
        !write(&q)
            .split("id   = \"a2\"")
            .next()
            .unwrap()
            .contains("corner")
    );
    let q = set(&p, "a5", "sides", Some("8")).unwrap();
    assert_eq!(read(&write(&q)).unwrap().project, q);
    for (id, key, value, says) in [
        ("a1", "size", Some("[10, 80]"), "art.shape.corner"),
        ("a1", "size", None, "size"),
        ("a3", "sides", Some("5"), "sides"),
        ("a3", "diameter", Some("-1"), "art.shape.size"),
        ("a6", "diameter", Some("10"), "art.shape.inner"),
        ("a7", "width", Some("41"), "art.shape.slot"),
        ("a1", "source", Some("\"g1\""), "source"),
    ] {
        let got = set(&p, id, key, value).unwrap_err();
        assert!(got.contains(says), "{id} {key}: {got}");
    }
}

#[test]
fn a_new_shape_goes_through_its_edit_exactly() {
    let p = project();
    for a in p.artwork.clone() {
        let mut q = p.clone();
        q.artwork.retain(|x| x.id != a.id);
        let e = Edit::Artwork(ArtworkEdit::add(None, &a));
        let r = apply(&q, &e).unwrap().0;
        assert_eq!(r.artwork(&a.id), Some(&a));
    }
}
