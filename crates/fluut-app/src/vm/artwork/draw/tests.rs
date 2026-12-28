// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::change::Change;
use crate::jobs::{Edit, Jobs};
use crate::session::tests::opened;
use fluut_model::project::pieces;
use std::sync::Arc;

const MM: DisplayUnit = DisplayUnit::Mm;

fn now(j: &Jobs) -> Arc<Snapshot> {
    j.snapshot.clone().unwrap()
}

fn send(j: &mut Jobs, c: Change) -> Arc<Snapshot> {
    j.edit(Edit::Change(c));
    j.wait_snapshot().unwrap()
}

fn draw(j: &mut Jobs, drawn: Drawn) -> Arc<Snapshot> {
    send(
        j,
        Change::Draw {
            sheet: "s1".into(),
            drawn: Box::new(drawn),
        },
    )
}

/// The box of `id` on `s1`, from the front left corner of the sheet.
fn lies(s: &Snapshot, id: &str) -> [f64; 4] {
    let l = s.lying["s1"].iter().find(|l| l.artwork == id).unwrap();
    l.bounds.unwrap()
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    (0..4).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn drag(tool: Tool, from: P2, to: P2) -> Drawn {
    dragged_shape(tool, from, to, MM).unwrap()
}

#[test]
fn a_drag_makes_the_shape() {
    let r = drag(Tool::Rectangle, [70.0, 40.0], [10.0, 10.0]);
    assert_eq!(r.centre, [40.0, 25.0]);
    let ArtworkKind::Rectangle { size, corner } = r.kind else {
        panic!("{r:?}");
    };
    assert_eq!([size[0].v, size[1].v], [60.0, 30.0]);
    assert_eq!(corner, Corners::SQUARE);

    // Round shapes go from the middle out.
    let c = drag(Tool::Circle, [50.0, 50.0], [53.0, 54.0]);
    assert_eq!(c.centre, [50.0, 50.0]);
    assert!(matches!(c.kind, ArtworkKind::Circle { diameter } if diameter.v == 10.0));
    let star = drag(Tool::Star, [50.0, 50.0], [90.0, 50.0]);
    let ArtworkKind::Star {
        diameter, inner, ..
    } = star.kind
    else {
        panic!("{star:?}");
    };
    assert_eq!((diameter.v, inner.v), (80.0, 35.0));

    // A slot goes from the middle of one end to the other.
    let s = drag(Tool::Slot, [20.0, 20.0], [20.0, 70.0]);
    assert_eq!((s.centre, s.turn), ([20.0, 45.0], 90.0));
    assert!(matches!(s.kind, ArtworkKind::Slot { length, .. } if length.v == 60.0));

    // Too small makes nothing.
    for t in Tool::ALL {
        assert_eq!(dragged_shape(t, [5.0, 5.0], [5.0, 5.0], MM), None);
    }
}

#[test]
fn each_tool_starts_from_a_shape_that_can_be_cut() {
    for unit in [MM, DisplayUnit::Inch] {
        for t in Tool::ALL {
            match start_shape(t, unit) {
                Some(k) => assert_eq!(k.check(), Ok(()), "{t:?}"),
                None => assert_eq!(t, Tool::Line),
            }
        }
    }
}

#[test]
fn an_arc_goes_through_its_middle_point() {
    // A half circle over the top, from the left to the right: clockwise.
    let s = sweep([0.0, 0.0], [10.0, 10.0], [20.0, 0.0]).unwrap();
    assert!((s + 180.0).abs() < 1e-6, "{s}");
    let s = sweep([0.0, 0.0], [10.0, -10.0], [20.0, 0.0]).unwrap();
    assert!((s - 180.0).abs() < 1e-6, "{s}");
    assert_eq!(sweep([0.0, 0.0], [10.0, 0.0], [20.0, 0.0]), None);
}

#[test]
fn a_path_is_written_about_its_middle() {
    let steps = [
        Step::Line([40.0, 10.0]),
        Step::Arc([45.0, 15.0], [40.0, 20.0]),
        // The second click of a double click.
        Step::Line([40.0, 20.0]),
    ];
    let d = path_shape([10.0, 10.0], &steps, true).unwrap();
    assert_eq!(d.centre, [27.5, 15.0]);
    let ArtworkKind::Curves { curves, .. } = &d.kind else {
        panic!("{d:?}");
    };
    let path = &curves[0].path;
    assert_eq!(path, "M -17.5 -5 L 12.5 -5 A 12.5 5 180 Z");
    assert_eq!(pieces(path).unwrap().len(), 3);
    // Nothing from a click alone.
    assert_eq!(path_shape([10.0, 10.0], &[], false), None);
    let same = [Step::Line([10.0, 10.0])];
    assert_eq!(path_shape([10.0, 10.0], &same, false), None);
}

#[test]
fn a_shape_is_drawn_where_the_pointer_was_as_one_step() {
    let mut j = opened("sheet");
    let before = now(&j);
    let s = draw(&mut j, drag(Tool::Rectangle, [10.0, 10.0], [70.0, 40.0]));
    let id = &s.project.artwork.last().unwrap().id;
    assert_eq!(id, "a4");
    assert!(
        near(lies(&s, "a4"), [10.0, 10.0, 70.0, 40.0]),
        "{:?}",
        lies(&s, "a4")
    );
    j.undo();
    let back = j.wait_snapshot().unwrap();
    assert_eq!(back.project, before.project);
    // A triangle's box is not about its middle.
    let mut three = drag(Tool::Polygon, [50.0, 50.0], [70.0, 50.0]);
    let ArtworkKind::Polygon { sides, .. } = &mut three.kind else {
        panic!("{three:?}");
    };
    *sides = 3;
    let s = draw(&mut j, three);
    let b = lies(&s, "a4");
    // The front side is 10 in front of the middle, and the point 20 behind.
    assert!(
        (b[1] - 40.0).abs() < 1e-6 && (b[3] - 70.0).abs() < 1e-6,
        "{b:?}"
    );
}

#[test]
fn a_setting_is_calculated_once_and_refused_when_it_cannot_be() {
    let mut j = opened("sheet");
    draw(&mut j, drag(Tool::Rectangle, [10.0, 10.0], [70.0, 40.0]));
    let typed = |j: &mut Jobs, key: &str, text: &str| {
        send(
            j,
            Change::Shape {
                artwork: "a4".into(),
                key: key.into(),
                text: text.into(),
                units: MM,
            },
        )
    };
    let s = typed(&mut j, "shape.size.0", "2*40");
    assert!(
        near(lies(&s, "a4"), [0.0, 10.0, 80.0, 40.0]),
        "{:?}",
        lies(&s, "a4")
    );
    let s = typed(&mut j, "shape.corner.style", "round");
    let ArtworkKind::Rectangle { corner, .. } = s.project.artwork("a4").unwrap().kind else {
        panic!();
    };
    assert_eq!((corner.style, corner.radius.v), (CornerStyle::Round, 4.0));
    let rows = setting_rows(&s.project.artwork("a4").unwrap().kind, MM);
    let keys: Vec<&str> = rows.iter().map(|r| r.key.as_str()).collect();
    assert_eq!(
        keys,
        [
            "shape.size.0",
            "shape.size.1",
            "shape.corner.style",
            "shape.corner.radius"
        ]
    );
    let mut kind = s.project.artwork("a4").unwrap().kind.clone();
    let was = kind.clone();
    for (key, text) in [
        ("shape.size.0", "0"),
        ("shape.size.0", "-5"),
        ("shape.size.1", "nonsense"),
        ("shape.corner.radius", "100"),
        ("shape.diameter", "5"),
    ] {
        assert!(
            set_setting(&mut kind, key, text, MM).is_err(),
            "{key} {text}"
        );
        assert_eq!(kind, was);
    }
    let mut six = start_shape(Tool::Polygon, MM).unwrap();
    assert!(set_setting(&mut six, "shape.sides", "2.5", MM).is_err());
    assert!(set_setting(&mut six, "shape.sides", "2", MM).is_err());
    set_setting(&mut six, "shape.sides", "4+4", MM).unwrap();
    assert!(matches!(six, ArtworkKind::Polygon { sides: 8, .. }));
}

#[test]
fn a_second_one_lies_beside_the_first() {
    let mut j = opened("sheet");
    let before = draw(&mut j, drag(Tool::Circle, [50.0, 50.0], [60.0, 50.0]));
    let s = send(
        &mut j,
        Change::Duplicate {
            sheet: Some("s1".into()),
            ids: vec!["a4".into(), "a2".into()],
        },
    );
    assert_eq!(s.project.artwork.len(), 6);
    let [a, b] = ["a5", "a6"].map(|id| s.project.artwork(id).unwrap());
    assert_eq!(a.kind, before.project.artwork("a4").unwrap().kind);
    assert_eq!(b.kind, before.project.artwork("a2").unwrap().kind);
    assert!(
        near(lies(&s, "a5"), [50.0, 30.0, 70.0, 50.0]),
        "{:?}",
        lies(&s, "a5")
    );
    // The toolpaths still cut the first ones only.
    for id in ["a5", "a6"] {
        assert!(crate::vm::artwork::users_of(&s, &[id.to_owned()]).is_empty());
    }
    j.undo();
    assert_eq!(j.wait_snapshot().unwrap().project, before.project);
}
