// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::session::tests::opened;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn reading(o: &Outcome, q: Quantity) -> Option<f64> {
    o.readings.iter().find(|x| x.what == q).map(|x| x.value)
}

fn plane(p: V, n: V) -> Shape {
    Shape::Plane { p, n }
}

#[test]
fn point_to_point_gives_the_distance_and_its_parts() {
    let o = measure(&[Shape::Point([1.0, 2.0, 3.0]), Shape::Point([4.0, 6.0, 3.0])]).unwrap();
    assert!(close(reading(&o, Quantity::Distance).unwrap(), 5.0));
    assert!(close(reading(&o, Quantity::Dx).unwrap(), 3.0));
    assert!(close(reading(&o, Quantity::Dy).unwrap(), 4.0));
    assert!(close(reading(&o, Quantity::Dz).unwrap(), 0.0));
    assert_eq!(o.readings[0].what, Quantity::Distance);
    assert_eq!(o.line, Some(([1.0, 2.0, 3.0], [4.0, 6.0, 3.0])));
}

#[test]
fn a_point_alone_gives_its_coordinates() {
    let o = measure(&[Shape::Point([1.5, -2.0, 7.0])]).unwrap();
    let v: Vec<_> = o.readings.iter().map(|x| (x.what, x.value)).collect();
    assert_eq!(
        v,
        [(Quantity::X, 1.5), (Quantity::Y, -2.0), (Quantity::Z, 7.0)]
    );
}

#[test]
fn point_to_face_is_the_normal_distance_either_way_round() {
    let face = plane([10.0, 10.0, 5.0], [0.0, 0.0, 1.0]);
    let p = Shape::Point([3.0, 4.0, -2.0]);
    for pair in [[p, face], [face, p]] {
        let o = measure(&pair).unwrap();
        assert_eq!(o.readings.len(), 1);
        assert_eq!(o.readings[0].what, Quantity::NormalDistance);
        assert!(close(o.readings[0].value, 7.0));
        // The line runs square to the face, to its foot.
        assert_eq!(o.line, Some(([3.0, 4.0, -2.0], [3.0, 4.0, 5.0])));
    }
}

#[test]
fn parallel_faces_give_their_distance_and_the_angle() {
    let top = plane([0.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
    let bottom = plane([5.0, 5.0, 0.0], [0.0, 0.0, -1.0]);
    let o = measure(&[top, bottom]).unwrap();
    assert_eq!(o.readings[0].what, Quantity::NormalDistance);
    assert!(close(o.readings[0].value, 20.0));
    assert!(close(reading(&o, Quantity::Angle).unwrap(), 180.0));
}

#[test]
fn faces_at_an_angle_give_only_the_angle_between_their_normals() {
    let top = plane([0.0, 0.0, 20.0], [0.0, 0.0, 1.0]);
    let side = plane([30.0, 0.0, 10.0], [1.0, 0.0, 0.0]);
    let o = measure(&[top, side]).unwrap();
    assert_eq!(o.readings.len(), 1);
    assert!(close(reading(&o, Quantity::Angle).unwrap(), 90.0));
    let h = 0.5_f64.sqrt();
    let chamfer = plane([30.0, 0.0, 20.0], [h, 0.0, h]);
    let o = measure(&[top, chamfer]).unwrap();
    assert!((reading(&o, Quantity::Angle).unwrap() - 45.0).abs() < 1e-9);
    assert!(reading(&o, Quantity::NormalDistance).is_none());
}

#[test]
fn circles_and_cylinders_give_radius_and_diameter() {
    let c = Shape::Circle {
        c: [0.0; 3],
        n: [0.0, 0.0, 1.0],
        r: 3.0,
    };
    let o = measure(&[c]).unwrap();
    assert!(close(reading(&o, Quantity::Radius).unwrap(), 3.0));
    assert!(close(reading(&o, Quantity::Diameter).unwrap(), 6.0));
    let hole = Shape::Cylinder {
        o: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        r: 4.25,
    };
    let o = measure(&[hole]).unwrap();
    assert!(close(reading(&o, Quantity::Diameter).unwrap(), 8.5));
}

#[test]
fn edges_meeting_at_a_corner_give_the_corner_angle() {
    let a = Shape::Line {
        a: [0.0; 3],
        b: [10.0, 0.0, 0.0],
    };
    let square = Shape::Line {
        a: [0.0, 5.0, 0.0],
        b: [0.0; 3],
    };
    let o = measure(&[a, square]).unwrap();
    assert!(close(reading(&o, Quantity::Angle).unwrap(), 90.0));
    // An obtuse corner keeps its size.
    let wide = Shape::Line {
        a: [0.0; 3],
        b: [-5.0, 5.0, 0.0],
    };
    let o = measure(&[a, wide]).unwrap();
    assert!((reading(&o, Quantity::Angle).unwrap() - 135.0).abs() < 1e-9);
    // Lines apart: the angle between them, at most 90 degrees.
    let apart = Shape::Line {
        a: [0.0, 9.0, 0.0],
        b: [-5.0, 14.0, 0.0],
    };
    let o = measure(&[a, apart]).unwrap();
    assert!((reading(&o, Quantity::Angle).unwrap() - 45.0).abs() < 1e-9);
}

#[test]
fn parallel_edges_give_their_distance() {
    let a = Shape::Line {
        a: [0.0; 3],
        b: [10.0, 0.0, 0.0],
    };
    let b = Shape::Line {
        a: [10.0, 4.0, 3.0],
        b: [2.0, 4.0, 3.0],
    };
    let o = measure(&[a, b]).unwrap();
    assert_eq!(o.readings[0].what, Quantity::LineDistance);
    assert!(close(o.readings[0].value, 5.0));
    assert!(close(reading(&o, Quantity::Angle).unwrap(), 0.0));
}

#[test]
fn hole_centres_and_axes() {
    let c = |x: f64| Shape::Circle {
        c: [x, 0.0, 0.0],
        n: [0.0, 0.0, 1.0],
        r: 2.0,
    };
    let o = measure(&[c(0.0), c(12.5)]).unwrap();
    assert!(close(reading(&o, Quantity::CentreDistance).unwrap(), 12.5));
    let cyl = |x: f64| Shape::Cylinder {
        o: [x, 0.0, 7.0],
        axis: [0.0, 0.0, 1.0],
        r: 2.0,
    };
    let o = measure(&[cyl(0.0), cyl(-6.0)]).unwrap();
    assert!(close(reading(&o, Quantity::AxisDistance).unwrap(), 6.0));
    let o = measure(&[Shape::Point([3.0, 4.0, 50.0]), cyl(0.0)]).unwrap();
    assert!(close(reading(&o, Quantity::AxisDistance).unwrap(), 5.0));
    // A hole's centre to a flat face.
    let top = plane([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
    let o = measure(&[c(0.0), top]).unwrap();
    assert!(close(reading(&o, Quantity::NormalDistance).unwrap(), 10.0));
}

#[test]
fn shapes_measure_has_no_answer_for() {
    let free = Shape::Surface;
    let top = plane([0.0; 3], [0.0, 0.0, 1.0]);
    assert!(measure(&[free, top]).is_none());
    let curve = Shape::Curve {
        a: [0.0; 3],
        b: [1.0, 1.0, 0.0],
        length: 2.0,
    };
    assert!(measure(&[curve, top]).is_none());
    // Alone, a curve gives its length and a free-form face nothing.
    assert!(close(
        reading(&measure(&[curve]).unwrap(), Quantity::Length).unwrap(),
        2.0
    ));
    assert!(measure(&[free]).unwrap().readings.is_empty());
}

#[test]
fn picks_start_again_after_two_and_a_second_click_takes_one_off() {
    let mut m = MeasureState::default();
    m.add(MeasurePick::Face(1));
    m.add(MeasurePick::Edge(2));
    assert_eq!(m.picks, [MeasurePick::Face(1), MeasurePick::Edge(2)]);
    m.add(MeasurePick::Edge(2));
    assert_eq!(m.picks, [MeasurePick::Face(1)]);
    m.add(MeasurePick::Edge(3));
    m.add(MeasurePick::Point([1.0, 0.0, 0.0]));
    assert_eq!(m.picks, [MeasurePick::Point([1.0, 0.0, 0.0])]);
    // Another scene: the picks are of the old one.
    m.scene = 7;
    m.keep_scene(7);
    assert_eq!(m.picks.len(), 1);
    m.keep_scene(8);
    assert!(m.picks.is_empty());
}

/// The block's top and bottom faces: the block's height, in mm and in
/// inches, with values to copy in the project unit.
#[test]
fn the_block_measures_its_height_in_the_project_unit() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let scene = &s.scenes["s1"];
    let flat = |z: f64| {
        scene
            .face_geom
            .iter()
            .position(|g| matches!(g, FaceGeom::Plane { normal, .. } if close(normal[2], z)))
            .map(|i| i as u32)
            .expect("a flat face")
    };
    let zs: Vec<f32> = scene.mesh.positions.iter().map(|p| p[2]).collect();
    let height = f64::from(zs.iter().copied().fold(f32::MIN, f32::max))
        - f64::from(zs.iter().copied().fold(f32::MAX, f32::min));
    let state = MeasureState {
        picks: vec![MeasurePick::Face(flat(-1.0)), MeasurePick::Face(flat(1.0))],
        ..MeasureState::default()
    };
    let vm = MeasureVm::new(Some(scene), &state, DisplayUnit::Mm);
    assert_eq!(vm.rows[0].label, "Distance along the normal");
    let mm: f64 = vm.rows[0].copy.parse().unwrap();
    assert!((mm - height).abs() < 1e-3, "{mm} vs {height}");
    assert!(vm.rows[0].text.ends_with(" mm"), "{}", vm.rows[0].text);
    assert!(vm.line.is_some());
    assert_eq!(vm.picked.len(), 2);
    assert!(vm.picked[0].starts_with("Face f-494."), "{}", vm.picked[0]);
    assert!(vm.copy_all.starts_with("Distance along the normal: "));
    let inch = MeasureVm::new(Some(scene), &state, DisplayUnit::Inch);
    let v: f64 = inch.rows[0].copy.parse().unwrap();
    assert!((v - height / 25.4).abs() < 1e-3, "{v}");
    assert!(inch.rows[0].text.ends_with(" in"), "{}", inch.rows[0].text);
}

#[test]
fn the_scene_knows_each_faces_body_and_shape() {
    let j = opened("holes");
    let s = j.snapshot.clone().unwrap();
    let scene = &s.scenes["s1"];
    assert_eq!(scene.face_body.len(), scene.faces.len());
    assert_eq!(scene.face_geom.len(), scene.faces.len());
    assert_eq!(scene.edge_body.len(), scene.edge_ids.len());
    assert_eq!(scene.edge_geom.len(), scene.edge_ids.len());
    assert!(!scene.body_ids.is_empty());
    assert!(
        scene
            .face_body
            .iter()
            .all(|b| (*b as usize) < scene.body_ids.len())
    );
    // The plate's holes are cylinders and their rims circles.
    let hole = scene
        .face_geom
        .iter()
        .position(|g| matches!(g, FaceGeom::Cylinder { .. }))
        .expect("a hole");
    let o = measure(&[shape(scene, MeasurePick::Face(hole as u32)).unwrap()]).unwrap();
    assert!(reading(&o, Quantity::Diameter).unwrap() > 0.0);
    let rim = scene
        .edge_geom
        .iter()
        .position(|g| matches!(g, EdgeGeom::Circle { .. }))
        .expect("a rim");
    let o = measure(&[shape(scene, MeasurePick::Edge(rim as u32)).unwrap()]).unwrap();
    assert!(reading(&o, Quantity::Radius).unwrap() > 0.0);
    // Vertices and centres to snap to.
    assert!(!scene.points.is_empty());
    let vm = MeasureVm::new(Some(scene), &MeasureState::default(), DisplayUnit::Mm);
    assert_eq!(vm.prompt, "Click a point, an edge or a face of the model.");
    assert!(vm.rows.is_empty());
}

#[test]
fn clicks_snap_to_the_nearest_point_shown() {
    use crate::scene::MeasurePoint;
    let scene = SetupScene {
        body_ids: vec!["b-1".into(), "b-2".into()],
        points: vec![
            MeasurePoint {
                at: [0.0, 0.0, 0.0],
                body: 0,
            },
            MeasurePoint {
                at: [10.0, 0.0, 0.0],
                body: 1,
            },
            MeasurePoint {
                at: [3.0, 0.0, 5.0],
                body: 0,
            },
        ],
        ..SetupScene::default()
    };
    // Seen from above, one screen unit per mm.
    let screen = |p: V| Some([p[0] as f32, p[1] as f32]);
    let near =
        |hidden: &[bool], section, at| nearest_point(&scene, hidden, section, screen, at, 4.0);
    assert_eq!(near(&[], None, [9.0, 1.0]), Some([10.0, 0.0, 0.0]));
    assert_eq!(near(&[], None, [2.0, 0.0]), Some([3.0, 0.0, 5.0]));
    assert_eq!(near(&[], None, [20.0, 0.0]), None);
    // A hidden body's points and points cut away are not picked.
    assert_eq!(near(&[false, true], None, [9.0, 1.0]), None);
    assert_eq!(
        near(&[], Some([0.0, 0.0, 1.0, 1.0]), [2.0, 0.0]),
        Some([0.0, 0.0, 0.0])
    );
}
