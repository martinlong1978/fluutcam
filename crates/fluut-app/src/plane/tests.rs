// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;

#[test]
fn the_hull_goes_round_all_points() {
    let square = vec![[0.0, 0.0], [4.0, 0.0], [4.0, 3.0], [0.0, 3.0]];
    let mut all = square.clone();
    all.extend([[1.0, 1.0], [2.0, 0.0], [4.0, 3.0], [3.9, 2.9]]);
    assert_eq!(hull(all), square);
    assert_eq!(hull(vec![[1.0, 2.0], [1.0, 2.0]]), [[1.0, 2.0]]);
    let line = hull(vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]]);
    assert_eq!(line, [[0.0, 0.0], [2.0, 2.0]]);
}

/// Every line of the hatch is in the shape and out of the sheet, and none is
/// missing: their length is that of the area.
#[test]
fn the_hatch_covers_what_is_past_the_edge_and_no_more() {
    let sheet = [0.0, 0.0, 100.0, 80.0];
    let shape = [[80.0, 60.0], [130.0, 70.0], [120.0, 110.0], [70.0, 90.0]];
    let step = 0.1;
    let lines = hatch(&shape, sheet, step);
    let mut covered = 0.0;
    for [a, b] in &lines {
        let mid = [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
        let on_sheet = mid[0] > 0.0 && mid[0] < 100.0 && mid[1] > 0.0 && mid[1] < 80.0;
        assert!(!on_sheet, "{mid:?}");
        for i in 0..4 {
            assert!(turn(shape[i], shape[(i + 1) % 4], mid) > -1e-6, "{mid:?}");
        }
        // Lines at 45°, `step` apart in x + y.
        covered += (b[0] - a[0]) * step;
    }
    // The area of the shape, less that of its part on the sheet, by a sum
    // over small squares.
    let mut area = 0.0;
    let small = 0.25;
    for i in 0..400 {
        for j in 0..400 {
            let p = [60.0 + small * f64::from(i), 40.0 + small * f64::from(j)];
            let inside = (0..4).all(|k| turn(shape[k], shape[(k + 1) % 4], p) >= 0.0);
            if inside && !(p[0] < 100.0 && p[1] < 80.0) {
                area += small * small;
            }
        }
    }
    assert!((covered - area).abs() < 0.02 * area, "{covered} {area}");
}

#[test]
fn artwork_on_the_sheet_has_no_hatch() {
    let shape = [[0.0, 0.0], [100.0, 0.0], [100.0, 80.0], [0.0, 80.0]];
    assert!(hatch(&shape, [0.0, 0.0, 100.0, 80.0], 3.0).is_empty());
    // A line alone, and a shape without points, have none either.
    assert!(hatch(&[[0.0, 0.0], [200.0, 0.0]], [0.0, 0.0, 10.0, 8.0], 3.0).is_empty());
    assert!(hatch(&[], [0.0; 4], 3.0).is_empty());
}

#[test]
fn the_pieces_of_a_scene_are_its_artwork() {
    let j = crate::session::tests::opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let scene = &s.scenes["s1"];
    let plane = Plane::new(scene);
    let names: Vec<&str> = plane.pieces.iter().map(|p| &*p.artwork).collect();
    assert_eq!(names, ["a1", "a2", "a3"]);
    let sheet = plane.sheet.unwrap();
    let mut next = 0;
    for p in &plane.pieces {
        assert_eq!(p.edges.start, next);
        next = p.edges.end;
        // As exact as the engine has it, in the frame of the sheet.
        let lying = (s.lying["s1"].iter()).find(|l| l.artwork == p.artwork);
        let want = lying.unwrap().bounds.unwrap();
        let got = p.bounds();
        for k in 0..4 {
            let v = got[k] - sheet[k % 2];
            assert!((v - want[k]).abs() < 0.021, "{}: {v} {want:?}", p.artwork);
        }
    }
    assert_eq!(next as usize, scene.edge_ids.len());
}
