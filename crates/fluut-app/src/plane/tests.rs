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

#[test]
fn a_map_does_what_its_affine_does() {
    let a = fluut_core::artwork::turned(30.0)
        .then(&Affine::scale(2.0, 0.5, 1.0))
        .then(&Affine::translation(fluut_geom::Vec3::new(3.0, -4.0, 0.0)));
    let b = fluut_core::artwork::turned(-75.0);
    let (m, n) = (Map2::from(&a), Map2::from(&b));
    let near = |p: P2, q: P2| (p[0] - q[0]).abs() < 1e-12 && (p[1] - q[1]).abs() < 1e-12;
    for p in [[0.0, 0.0], [7.0, -2.0], [-1.5, 9.0]] {
        let q = |a: &Affine| {
            let q = a.apply_point(Point3::new(p[0], p[1], 0.0));
            [q.x(), q.y()]
        };
        assert!(near(m.apply(p), q(&a)));
        assert!(near(m.then(&n).apply(p), q(&a.then(&b))));
        assert!(near(Map2::default().apply(p), p));
        // Counted from another place, the points land on the same spots.
        let o = [5.0, 6.0];
        let moved = m.from_origin(o).apply([p[0] - o[0], p[1] - o[1]]);
        let want = m.apply(p);
        assert!(near([moved[0] + o[0], moved[1] + o[1]], want));
    }
}

/// The ends, middles and centres are exact, and a circle has a centre only.
#[test]
fn the_spots_of_the_curves_are_exact() {
    let j = crate::session::tests::opened("sheet");
    let s = j.snapshot.clone().unwrap();
    let scene = &s.scenes["s1"];
    let plane = &scene.plane;
    let of = |name: &str, k: Spot| {
        let r = plane.piece(name).unwrap().edges.clone();
        let all = plane
            .spots
            .iter()
            .filter(move |x| r.contains(&x.2) && x.1 == k);
        all.map(|x| x.0).collect::<Vec<_>>()
    };
    // The triangle.
    assert_eq!(of("a2", Spot::End).len(), 6);
    assert_eq!(of("a2", Spot::Middle).len(), 3);
    assert!(of("a2", Spot::Centre).is_empty());
    // The two holes.
    assert_eq!(of("a3", Spot::Centre).len(), 2);
    assert!(of("a3", Spot::End).is_empty() && of("a3", Spot::Middle).is_empty());
    for (i, p) in plane.pieces.iter().enumerate() {
        for e in p.edges.clone() {
            assert_eq!(plane.piece_at(e), Some(i));
        }
    }
    assert_eq!(plane.piece_at(scene.edge_ids.len() as u32), None);

    // An arc of 100 degrees of a circle.
    let at = |deg: f64| {
        let (s, c) = libm::sincos(deg.to_radians());
        [3.0 + 5.0 * c, 4.0 + 5.0 * s]
    };
    for n in [7, 8] {
        let points: Vec<P2> = (0..=n)
            .map(|k| at(20.0 + 100.0 / f64::from(n) * f64::from(k)))
            .collect();
        let lines: Vec<Seg> = (points.windows(2))
            .map(|w| Seg {
                a: w[0],
                b: w[1],
                curve: 0,
            })
            .collect();
        let up = |p: P2| [p[0], p[1], 0.0];
        let g = EdgeGeom::Circle {
            centre: [3.0, 4.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            radius: 5.0,
            a: up(at(20.0)),
            b: up(at(120.0)),
        };
        let middle = spots_of(&g, &lines)
            .find(|x| x.1 == Spot::Middle)
            .unwrap()
            .0;
        let want = at(70.0);
        assert!((middle[0] - want[0]).abs() + (middle[1] - want[1]).abs() < 1e-9);
    }
}
