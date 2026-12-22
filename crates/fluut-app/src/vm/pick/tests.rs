// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::jobs::Jobs;
use crate::scene::{FaceGeom, FaceKind};
use crate::session::tests::opened;
use ToolpathTypeId as T;
use std::sync::Arc;

/// `plate2d` with a new toolpath of `kind`.
fn with_toolpath(kind: T) -> (Jobs, String) {
    let mut j = opened("plate2d");
    j.add_toolpath("s1", kind);
    j.wait();
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].toolpaths.last().unwrap().id.clone();
    (j, id)
}

fn run(j: &mut Jobs, e: Edit) -> Arc<Snapshot> {
    j.edit(e);
    j.wait_snapshot().unwrap()
}

#[test]
fn filters_follow_the_field() {
    let f = PickFilter::of;
    assert_eq!(f(T::Pocket2d, "geometry.drive_faces"), PickFilter::Faces);
    assert_eq!(f(T::Parallel, "geometry.check_faces"), PickFilter::Faces);
    assert_eq!(f(T::Drill, "geometry.drive_faces"), PickFilter::Cylinders);
    assert_eq!(f(T::Bore, "geometry.drive_faces"), PickFilter::Cylinders);
    assert_eq!(f(T::Drill, "geometry.drive_curves"), PickFilter::Curves);
    assert_eq!(
        f(T::Parallel, "geometry.boundary.curves"),
        PickFilter::Curves
    );
}

#[test]
fn a_click_toggles_and_each_toggle_undoes() {
    let (mut j, id) = with_toolpath(T::Pocket2d);
    let mut m = PickMode::new(T::Pocket2d, &id, "geometry.drive_faces");
    let f = Sel::Face("f-588.14".into());
    let s = j.snapshot.clone().unwrap();
    let e = m.hit(&s, &f).unwrap();
    let s = run(&mut j, e);
    assert_eq!(
        selected(&s, &id, "geometry.drive_faces"),
        std::slice::from_ref(&f)
    );
    let e = m.hit(&s, &Sel::Face("f-588.0".into())).unwrap();
    let s = run(&mut j, e);
    assert_eq!(selected(&s, &id, "geometry.drive_faces").len(), 2);
    let e = m.hit(&s, &f).unwrap();
    let s = run(&mut j, e);
    assert_eq!(
        selected(&s, &id, "geometry.drive_faces"),
        [Sel::Face("f-588.0".into())]
    );
    j.undo();
    j.wait();
    let s = j.snapshot.clone().unwrap();
    assert_eq!(selected(&s, &id, "geometry.drive_faces").len(), 2);
    // What is not in the scene or the field is refused.
    assert!(m.hit(&s, &Sel::Face("f-999.0".into())).is_none());
    assert!(m.hit(&s, &Sel::Edge("e-588.0".into())).is_none());
    assert!(m.hit(&s, &Sel::Body("b-588".into())).is_none());
}

#[test]
fn clear_and_remove() {
    let (mut j, id) = with_toolpath(T::Pocket2d);
    let path = "geometry.drive_faces";
    let mut m = PickMode::new(T::Pocket2d, &id, path);
    let (a, b) = (Sel::Face("f-588.0".into()), Sel::Face("f-588.1".into()));
    for x in [&a, &b] {
        let s = j.snapshot.clone().unwrap();
        let e = m.hit(&s, x).unwrap();
        run(&mut j, e);
    }
    let s = j.snapshot.clone().unwrap();
    let s = run(&mut j, remove_edit(&s, &id, path, &a));
    assert_eq!(selected(&s, &id, path), [b]);
    let s = run(&mut j, clear_edit(&id, path));
    assert!(selected(&s, &id, path).is_empty());
    assert!(!s.project.toolpath(&id).unwrap().1.params.is_set(path));
}

#[test]
fn hole_pickers_take_only_cylinders() {
    let j = opened("holes");
    let s = j.snapshot.clone().unwrap();
    let st = &s.project.setups[0];
    let id = st.toolpaths[0].id.clone();
    let scene = &s.scenes[&st.id];
    let of = |k: FaceKind| {
        let i = scene.face_kinds.iter().position(|x| *x == k).unwrap();
        Sel::Face(scene.faces[i].clone())
    };
    let m = PickMode::new(T::Drill, &id, "geometry.drive_faces");
    assert!(!m.accepts(&s, &of(FaceKind::Plane)));
    assert_eq!(scene.face_kinds.len(), scene.faces.len());
    assert!(m.accepts(&s, &of(FaceKind::Cylinder)));
}

#[test]
fn curve_fields_take_edges_and_planar_faces_and_offer_the_closed_loop() {
    let (mut j, id) = with_toolpath(T::Contour2d);
    let path = "geometry.drive_curves";
    let mut m = PickMode::new(T::Contour2d, &id, path);
    let s = j.snapshot.clone().unwrap();
    let scene = s.scenes["s1"].clone();
    // A top or floor loop comes first; the pocket rim has 8 edges.
    assert!(!scene.edge_loops.is_empty());
    let e16 = Sel::Edge("e-588.16".into());
    assert!(m.accepts(&s, &e16));
    assert!(m.accepts(&s, &Sel::Face("f-588.14".into())));
    let e = m.hit(&s, &e16).unwrap();
    let s = run(&mut j, e);
    assert!(!m.offer.is_empty());
    let n = m.offer.len() + 1;
    let e = m.accept_offer(&s).unwrap();
    let s = run(&mut j, e);
    let items = selected(&s, &id, path);
    assert_eq!(items.len(), n);
    assert_eq!(items[0], e16);
    assert!(m.offer.is_empty());
    assert!(m.accept_offer(&s).is_none());
    // Removing an edge offers nothing.
    let e = m.hit(&s, &e16).unwrap();
    run(&mut j, e);
    assert!(m.offer.is_empty());
}

#[test]
fn wire_curves_chain_into_closed_loops() {
    let j = opened("plate");
    let s = j.snapshot.clone().unwrap();
    let scene = s.scenes.values().next().unwrap();
    assert!(!scene.edge_ids.is_empty(), "wire curves are pickable");
    assert_eq!(scene.edges.ranges.len(), scene.edge_ids.len());
    assert!(scene.faces.is_empty());
    assert!(!scene.edge_loops.is_empty());
}

#[test]
fn highlight_shows_the_picked_field_or_the_whole_toolpath() {
    let (mut j, id) = with_toolpath(T::Pocket2d);
    let path = "geometry.drive_faces";
    let mut m = PickMode::new(T::Pocket2d, &id, path);
    let s = j.snapshot.clone().unwrap();
    let e = m.hit(&s, &Sel::Face("f-588.14".into())).unwrap();
    let s = run(&mut j, e);
    let scene = s.scenes["s1"].clone();
    let at = scene.faces.iter().position(|f| f == "f-588.14").unwrap() as u32;
    let sel = Selection::Toolpath(id.clone());
    assert_eq!(highlight(&s, &scene, &sel, None).faces, [at]);
    m.hover = Some(Sel::Face("f-588.0".into()));
    let h = highlight(&s, &scene, &sel, Some(&m));
    assert_eq!(h.faces, [at]);
    assert!(h.hover_face.is_some());
    // Another field being picked shows that field alone.
    let other = PickMode::new(T::Pocket2d, &id, "geometry.excluded_faces");
    assert!(highlight(&s, &scene, &sel, Some(&other)).faces.is_empty());
    assert!(
        highlight(&s, &scene, &Selection::Setup("s1".into()), None)
            .faces
            .is_empty()
    );
}

#[test]
fn a_body_pick_toggles_the_whole_body_from_any_of_its_faces_or_curves() {
    let mut j = opened("plate");
    let s = j.snapshot.clone().unwrap();
    let mut m = PickMode::for_setup("s1", SetupPick::Bodies);
    assert!(m.picks_bodies());
    // The scene it picks in holds every body, whatever the Setup machines.
    assert!(
        m.scene(&s)
            .is_some_and(|sc| sc.edge_ids.iter().any(|e| e.starts_with("e-2.")))
    );
    assert_eq!(
        m.current(&s),
        [Sel::Body("b-1".into()), Sel::Body("b-2".into())]
    );
    let e = m.hit(&s, &Sel::Edge("e-2.0".into())).unwrap();
    assert!(!m.done, "a body pick stays open");
    let s = run(&mut j, e);
    assert_eq!(m.current(&s), [Sel::Body("b-1".into())]);
    // The tint covers the body's curves.
    let sc = s.all_bodies.as_ref().unwrap();
    let h = highlight(&s, sc, &Selection::Setup("s1".into()), Some(&m));
    assert!(!h.edges.is_empty());
    // Picking it again puts it back; the last one cannot go.
    let e = m.hit(&s, &Sel::Edge("e-2.1".into())).unwrap();
    let s = run(&mut j, e);
    assert!(s.project.setup("s1").unwrap().geometry.is_none());
    let e = m.hit(&s, &Sel::Edge("e-1.0".into())).unwrap();
    let s = run(&mut j, e);
    assert!(m.hit(&s, &Sel::Edge("e-2.0".into())).is_none());
    assert!(m.hit(&s, &Sel::Edge("e-1.0".into())).is_some());
    // Undo steps back through the picks.
    j.undo();
    j.undo();
    j.undo();
    j.wait();
    assert!(
        j.snapshot
            .clone()
            .unwrap()
            .project
            .setup("s1")
            .unwrap()
            .geometry
            .is_none()
    );
}

#[test]
fn a_body_pick_chooses_the_stock_body_and_ends() {
    let mut j = opened("plate");
    let s = j.snapshot.clone().unwrap();
    let mut m = PickMode::for_setup("s1", SetupPick::StockBody);
    let e = m.hit(&s, &Sel::Edge("e-2.0".into())).unwrap();
    assert!(m.done);
    let s = run(&mut j, e);
    assert_eq!(m.current(&s), [Sel::Body("b-2".into())]);
}

#[test]
fn a_direction_pick_takes_planar_and_cylindrical_faces_and_ends() {
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let sc = s.scenes["s1"].clone();
    let mut m = PickMode::for_setup("s1", SetupPick::XAxis);
    assert!(!m.picks_bodies());
    assert_eq!(m.scene(&s).map(|x| x.faces.len()), Some(sc.faces.len()));
    let kinds: Vec<FaceKind> = sc.face_kinds.clone();
    for (i, f) in sc.faces.iter().enumerate() {
        let ok = matches!(kinds[i], FaceKind::Plane | FaceKind::Cylinder);
        assert_eq!(m.accepts(&s, &Sel::Face(f.clone())), ok, "{f}");
    }
    let flat = sc
        .faces
        .iter()
        .zip(&kinds)
        .find(|(_, k)| **k == FaceKind::Plane)
        .map(|(f, _)| f.clone())
        .unwrap();
    let e = m.hit(&s, &Sel::Face(flat.clone())).unwrap();
    assert!(m.done);
    let s = run(&mut j, e);
    assert_eq!(m.current(&s), [Sel::Face(flat)]);
}

#[test]
fn an_axis_of_the_model_is_a_direction_and_ends_the_pick() {
    use fluut_model::project::AxisDir;
    let mut j = opened("block");
    let s = j.snapshot.clone().unwrap();
    // Body picks take no axis.
    assert!(!PickMode::for_setup("s1", SetupPick::Bodies).picks_direction());
    let mut m = PickMode::for_setup("s1", SetupPick::Bodies);
    assert!(m.hit_axis(&s, AxisDir::PosX).is_none());
    // A direction pick takes it, both ways, as the dropdown does.
    let mut m = PickMode::for_setup("s1", SetupPick::ToolAxis);
    assert!(m.picks_direction());
    let e = m.hit_axis(&s, AxisDir::NegY).unwrap();
    assert!(m.done);
    let s = run(&mut j, e);
    assert_eq!(
        s.project.setup("s1").unwrap().orientation,
        Some(Orientation::ThreeAxis {
            tool_axis: AxisPick::Axis(AxisDir::NegY),
            x_axis: AxisPick::Axis(AxisDir::PosX),
        })
    );
    // The scene of the Setup knows where the model's axes now point in W:
    // the model's -Y is up.
    let axes = s.scenes["s1"].model_axes.unwrap();
    assert!((axes[1][2] + 1.0).abs() < 1e-5, "{axes:?}");
}

#[test]
fn a_refused_direction_pick_says_why_and_stays_open() {
    use fluut_model::project::AxisDir;
    let j = opened("shaft");
    let s = j.snapshot.clone().unwrap();
    let id = s.project.setups[0].id.clone();
    // A = 0 along the shaft's own round face: no edit, a message, still picking.
    let mut m = PickMode::for_setup(&id, SetupPick::AZero);
    assert!(m.hit(&s, &Sel::Face("f-354.0".into())).is_none());
    assert!(!m.done);
    let why = m.refused.clone().unwrap();
    assert!(why.contains("along the rotary axis"), "{why}");
    // The triad's +Z lies along the shaft too; -Y is taken and clears it.
    assert!(m.hit_axis(&s, AxisDir::PosZ).is_none());
    assert!(m.refused.is_some() && !m.done);
    assert!(m.hit_axis(&s, AxisDir::NegY).is_some());
    assert!(m.done && m.refused.is_none());
}

/// Which field of a new toolpath the picked face or edge goes into (#72).
#[test]
fn a_pick_seeds_the_field_that_takes_it() {
    let j = opened("block");
    let s = j.snapshot.clone().unwrap();
    let scene = s.scenes.get("s1").unwrap();
    // A flat face that faces along the tool axis, and one along it.
    let face = |up: f64| {
        let i = scene
            .face_geom
            .iter()
            .position(|g| {
                matches!(g, FaceGeom::Plane { normal, .. } if (normal[2].abs() - up).abs() < 1e-6)
            })
            .unwrap();
        Selection::Face {
            setup: "s1".into(),
            face: scene.faces[i].clone(),
        }
    };
    let edge = Selection::Edge {
        setup: "s1".into(),
        edge: scene.edge_ids[0].clone(),
    };
    let field = |kind, sel: &Selection| seed(&s, kind, sel).map(|(p, _)| p);
    let (plane, wall) = (face(1.0), face(0.0));
    assert_eq!(field(T::Pocket2d, &plane), Some("geometry.drive_faces"));
    assert_eq!(field(T::Pocket2d, &wall), None);
    // A contour follows a wall's foot, or a floor's loops.
    assert_eq!(field(T::Contour2d, &wall), Some("geometry.drive_faces"));
    assert_eq!(field(T::Contour2d, &plane), Some("geometry.drive_curves"));
    assert_eq!(field(T::Contour2d, &edge), Some("geometry.drive_curves"));
    assert_eq!(field(T::Parallel, &wall), Some("geometry.drive_faces"));
    // Holes are picked by their walls, and Manual NC has no geometry.
    assert_eq!(field(T::Drill, &plane), None);
    assert_eq!(field(T::ManualNc, &plane), None);
    assert_eq!(field(T::Parallel, &edge), None);
    assert_eq!(field(T::Pocket2d, &Selection::None), None);
}
