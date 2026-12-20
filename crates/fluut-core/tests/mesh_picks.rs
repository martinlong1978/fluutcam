// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picked faces of a mesh (D03 §1.2, CH-06) in a project: what is stored,
//! and what becomes of it when the STL file changes.

use fluut_core::entities::{FaceInfo, Param, bodies};
use fluut_core::reimport::MatchedBy;
use fluut_core::{JobState, Session, Targets};
use fluut_geom::Point3;
use fluut_model::edit::Edit;
use fluut_model::project::{DisplayUnit, SetupKind};
use fluut_model::{PValue, ToolpathTypeId};
use fluut_topo::synth::{self, Tri, extrude, filleted, moved, pocket_block};
use std::path::PathBuf;

const FACES: &str = "geometry.drive_faces";

/// A project `p.fluut` with `part.stl` imported and a Setup.
fn project(name: &str, t: &[Tri]) -> (Session, PathBuf) {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("mesh-picks-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    write(&d, t);
    let mut s = Session::new_project(
        &d.join("p.fluut"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    )
    .unwrap();
    s.import_model(&d.join("part.stl")).unwrap();
    s.add_setup(SetupKind::ThreeAxis, None, "Setup 1").unwrap();
    (s, d)
}

fn write(d: &std::path::Path, t: &[Tri]) {
    std::fs::write(d.join("part.stl"), synth::stl(t)).unwrap();
}

/// The one face of the model that `f` tells.
fn face(s: &Session, f: impl Fn(&FaceInfo) -> bool) -> FaceInfo {
    let mut v: Vec<FaceInfo> = bodies(&s.store)
        .into_iter()
        .flat_map(|b| b.faces)
        .filter(f)
        .collect();
    assert_eq!(v.len(), 1, "{v:?}");
    v.remove(0)
}

fn floor(s: &Session) -> FaceInfo {
    face(s, |f| f.bounds[2] == 12.0 && f.bounds[5] == 12.0)
}

/// Adds a toolpath on face `id` and gives its id.
fn pick(s: &mut Session, ty: ToolpathTypeId, id: &str) -> String {
    let t = s.add_toolpath("s1", ty, "T").unwrap();
    let v = format!("[{{ face = \"{id}\" }}]");
    s.apply(Edit::set_toolpath_field(&t, FACES, Some(&v)))
        .unwrap();
    t
}

fn picked(s: &Session, t: &str) -> Vec<String> {
    match s.project.toolpath(t).unwrap().1.params.get(FACES) {
        Some(PValue::Selection(v)) => v.iter().map(|x| x.id().to_owned()).collect(),
        x => panic!("{x:?}"),
    }
}

/// As another program might write the same part: the triangles backwards,
/// each from another corner.
fn shuffled(t: &[Tri]) -> Vec<Tri> {
    t.iter().rev().map(|&[a, b, c]| [b, c, a]).collect()
}

fn calculated(s: &mut Session) -> Vec<String> {
    let r = s.calculate(&Targets::All);
    assert_eq!(r.len(), 1);
    if matches!(r[0].state, JobState::Done { .. }) {
        assert!(r[0].stats.is_some_and(|x| x.cut_length > 0.0));
        return Vec::new();
    }
    r[0].diagnostics.iter().map(|d| d.code.clone()).collect()
}

#[test]
fn the_model_lists_the_faces_of_a_mesh_as_a_user_picks_them() {
    let (s, _) = project("list", &extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0));
    let b = &bodies(&s.store)[0];
    assert_eq!(b.faces.len(), 7);
    let n = |f: &FaceInfo| f.params["triangles"].clone();
    let top = face(&s, |f| f.bounds[2] == 30.0);
    assert_eq!((top.kind, n(&top)), ("plane", Param::Num(2.0)));
    assert_eq!(top.params["normal"], Param::Vec([0.0, 0.0, 1.0]));
    assert_eq!(top.params["normal_is_vertical"], Param::Bool(true));
    let round = face(&s, |f| f.kind == "mesh");
    assert_eq!(n(&round), Param::Num(36.0));
    let want = [52.0, 0.0, 22.0, 60.0, 40.0, 30.0];
    for (a, b) in round.bounds.iter().zip(want) {
        assert!((a - b).abs() < 1e-5, "{:?}", round.bounds);
    }
}

#[test]
fn a_pick_survives_the_same_part_in_another_order() {
    let part = pocket_block();
    let (mut s, d) = project("order", &part);
    let id = floor(&s).id;
    let t = pick(&mut s, ToolpathTypeId::Pocket2d, &id);
    assert_eq!(calculated(&mut s), Vec::<String>::new());
    s.save().unwrap();
    s.close();
    // While the project is closed: the stored id still names the floor.
    write(&d, &shuffled(&part));
    let mut s = Session::open(&d.join("p.fluut"), &[]).unwrap();
    assert_eq!(picked(&s, &t), [floor(&s).id]);
    assert_eq!(calculated(&mut s), Vec::<String>::new());
    let r = s.reimport("g1").unwrap();
    assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
    assert_eq!(picked(&s, &t), [id]);
}

#[test]
fn a_flat_that_changed_is_found_by_its_plane() {
    let part = pocket_block();
    let (mut s, d) = project("wider", &part);
    let id = floor(&s).id;
    let t = pick(&mut s, ToolpathTypeId::Pocket2d, &id);
    // The pocket is 5 mm longer.
    let longer = |p: Point3| {
        let x = if p.x() == 45.0 { 50.0 } else { p.x() };
        Point3::new(x, p.y(), p.z())
    };
    write(&d, &part.iter().map(|x| x.map(longer)).collect::<Vec<_>>());
    let r = s.reimport("g1").unwrap();
    let now = floor(&s).id;
    assert_ne!(now, id);
    assert_eq!(r.matching.ids[&id], (now.clone(), MatchedBy::Surface));
    assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
    assert_eq!(picked(&s, &t), [now]);
    assert_eq!(calculated(&mut s), Vec::<String>::new());
}

#[test]
fn a_curved_face_that_changed_is_reported_and_never_another_one() {
    let (mut s, d) = project("fillet", &extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0));
    let id = face(&s, |f| f.kind == "mesh").id;
    let t = pick(&mut s, ToolpathTypeId::Parallel, &id);
    assert_eq!(calculated(&mut s), Vec::<String>::new());
    s.save().unwrap();
    let new = extrude(&filleted(60.0, 30.0, 5.0, 18), 40.0);
    write(&d, &new);
    let r = s.reimport("g1").unwrap();
    assert_eq!(r.unmatched.len(), 1);
    assert_eq!((&r.unmatched[0].id, &r.unmatched[0].owner), (&id, &t));
    assert!(
        r.diagnostics
            .iter()
            .any(|x| x.code == "model.reimport.unmatched")
    );
    // Kept as it was, and refused until it is picked again.
    assert_eq!(picked(&s, &t), std::slice::from_ref(&id));
    let missing = ["param.geometry.selection.missing"];
    assert_eq!(calculated(&mut s), missing);
    s.close();
    // The same when the file changed while the project was closed.
    let mut s = Session::open(&d.join("p.fluut"), &[]).unwrap();
    assert!(
        s.warnings
            .iter()
            .any(|x| x.code == "model.geometry.changed")
    );
    assert_eq!(picked(&s, &t), [id]);
    assert_eq!(calculated(&mut s), missing);
}

#[test]
fn the_bodies_of_a_file_may_change_places() {
    let a = pocket_block();
    let b = moved(
        &extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0),
        [100.0, 0.0, 0.0],
    );
    let both = |x: &[Tri], y: &[Tri]| [x, y].concat();
    let (mut s, d) = project("bodies", &both(&a, &b));
    let id = floor(&s).id;
    assert!(id.starts_with("f-1."));
    let t = pick(&mut s, ToolpathTypeId::Pocket2d, &id);
    write(&d, &both(&b, &a));
    let r = s.reimport("g1").unwrap();
    assert!(r.unmatched.is_empty(), "{:?}", r.unmatched);
    assert_eq!(r.matching.new_id("b-1"), Some("b-2"));
    assert_eq!(r.matching.new_id("b-2"), Some("b-1"));
    let now = floor(&s).id;
    assert_eq!(now, id.replace("f-1.", "f-2."));
    assert_eq!(picked(&s, &t), [now]);
}

#[test]
fn a_setup_takes_its_axes_from_the_flats_of_a_mesh() {
    use fluut_core::SetupFrame;
    use fluut_model::setup::resolve_setup;
    let (mut s, _) = project("axes", &extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0));
    let right = face(&s, |f| f.bounds[0] == 60.0);
    let top = face(&s, |f| f.bounds[2] == 30.0);
    let round = face(&s, |f| f.kind == "mesh");
    let mut frame = |z: &str, x: &str| {
        let v = format!("{{ tool_axis = {{ face = \"{z}\" }}, x_axis = {{ face = \"{x}\" }} }}");
        s.apply(Edit::set_setup_field("s1", "orientation", Some(&v)))
            .unwrap();
        let r = resolve_setup(&s.project, "s1").unwrap();
        SetupFrame::new(&r, s.store.bodies().cloned().collect())
    };
    // The right wall up, and X along the old Z: 30 × 40 and 60 high.
    let f = frame(&right.id, &top.id).unwrap();
    let size = f.model.max - f.model.min;
    for (a, b) in [size.x(), size.y(), size.z()]
        .iter()
        .zip([30.0, 40.0, 60.0])
    {
        assert!((a - b).abs() < 1e-4, "{size:?}");
    }
    let e = frame(&round.id, &top.id).unwrap_err();
    assert_eq!(e.code, "setup.orientation.pick");
    let e = frame("f-1.1", &top.id).unwrap_err();
    assert_eq!(e.code, "setup.orientation.pick");
}
