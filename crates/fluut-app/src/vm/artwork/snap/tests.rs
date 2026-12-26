// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::plane::{Cells, Piece, Seg};

/// A sheet of 100 × 80 with two lines that cross at (30, 30), one artwork
/// each, and one that is dragged.
fn plane() -> Plane {
    let line = |a: P2, b: P2, curve| Seg { a, b, curve };
    let segs = vec![
        line([20.0, 20.0], [40.0, 40.0], 0),
        line([20.0, 40.0], [40.0, 20.0], 1),
        line([70.0, 10.0], [90.0, 10.0], 2),
    ];
    let piece = |i: u32| Piece {
        artwork: format!("a{i}"),
        edges: i..i + 1,
        hull: vec![segs[i as usize].a, segs[i as usize].b],
    };
    Plane {
        pieces: (0..3).map(piece).collect(),
        sheet: Some([0.0, 0.0, 100.0, 80.0]),
        spots: (segs.iter())
            .flat_map(|s| [(s.a, Spot::End, s.curve), (s.b, Spot::End, s.curve)])
            .collect(),
        boxes: Vec::new(),
        cells: Cells::new(segs),
    }
}

const STILL: Option<Map2> = Some(Map2 {
    x: [1.0, 0.0],
    y: [0.0, 1.0],
    o: [0.0; 2],
});

#[test]
fn a_point_goes_to_the_nearest_place() {
    let p = plane();
    let all = [STILL, STILL, None];
    let c = Catcher::new(&p, &all, None, 2.0).unwrap();
    let got = |p| c.point(p).map(|f| (f.kind, f.at));
    assert_eq!(got([20.5, 21.0]), Some((Kind::End, [20.0, 20.0])));
    assert_eq!(got([30.4, 29.0]), Some((Kind::Crossing, [30.0, 30.0])));
    assert_eq!(got([51.0, 41.0]), Some((Kind::SheetCentre, [50.0, 40.0])));
    assert_eq!(got([99.0, 79.5]), Some((Kind::SheetEdge, [100.0, 80.0])));
    assert_eq!(got([50.0, 1.0]), Some((Kind::SheetEdge, [50.0, 0.0])));
    assert_eq!(got([25.0, 60.0]), None);
    // What is dragged does not catch at itself.
    assert_eq!(got([70.0, 10.0]), None);
    // Artwork that has been dragged is where the user sees it.
    let moved = Map2 {
        o: [0.0, 30.0],
        ..Map2::default()
    };
    let all = [Some(moved), STILL, None];
    let c = Catcher::new(&p, &all, None, 2.0).unwrap();
    let at = c.point([20.0, 51.0]).unwrap().at;
    assert_eq!(at, [20.0, 50.0]);
    assert_eq!(c.point([20.0, 19.0]), None);
}

#[test]
fn a_box_goes_in_line() {
    let p = plane();
    let all = [STILL, STILL, None];
    let c = Catcher::new(&p, &all, None, 2.0).unwrap();
    // Its right side with the right side of the crossing lines.
    let (d, f) = c.along(0, [21.7, 60.0, 41.0, 70.0]).unwrap();
    assert_eq!(f.kind, Kind::InLine);
    assert!((d + 1.0).abs() < 1e-9);
    assert_eq!(f.line, Some([[40.0, 20.0], [40.0, 70.0]]));
    // Its middle with their middle, and not with a side.
    let (d, f) = c.along(0, [28.0, 60.0, 33.0, 70.0]).unwrap();
    assert_eq!((d, f.kind), (-0.5, Kind::InLine));
    assert!(c.along(0, [31.0, 60.0, 49.0, 70.0]).is_none());
    // The sheet goes first where both are.
    let (_, f) = c.along(1, [60.0, 1.0, 64.0, 6.0]).unwrap();
    assert_eq!(f.kind, Kind::SheetEdge);
    let (d, f) = c.along(1, [60.0, 38.0, 64.0, 43.0]).unwrap();
    assert_eq!((d, f.kind), (-0.5, Kind::SheetCentre));
}

#[test]
fn the_grid_is_last_and_catches_from_less_far() {
    let p = plane();
    let all = [STILL, STILL, None];
    let c = Catcher::new(&p, &all, Some(5.0), 2.0).unwrap();
    let (d, f) = c.along(0, [64.2, 60.0, 71.9, 70.0]).unwrap();
    assert!((d - 0.8).abs() < 1e-9);
    assert_eq!((f.kind, f.at[0]), (Kind::Grid, 65.0));
    assert!(c.along(0, [63.8, 60.0, 72.0, 70.0]).is_none());
    // A side of a handle.
    let (d, f) = c.side(1, [64.0, 54.5]).unwrap();
    assert_eq!((d, f.kind), (0.5, Kind::Grid));
    let (_, f) = c.side(0, [40.4, 54.0]).unwrap();
    assert_eq!(f.kind, Kind::InLine, "other artwork before the grid");
}
