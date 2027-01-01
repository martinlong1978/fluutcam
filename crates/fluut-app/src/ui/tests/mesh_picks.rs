// SPDX-License-Identifier: MIT OR Apache-2.0

//! One click picks a whole flat or blend of an STL mesh (CH-06, #52).

use super::editing::{click_entity, gpu_harness, newer};
use super::setup_edit::on_screen;
use super::*;
use crate::scene::{FaceKind, SetupScene};
use crate::vm::pick::{PickMode, SetupPick, highlight, selected};
use fluut_model::project::{AxisPick, Orientation, SetupKind};
use fluut_model::{Sel, ToolpathTypeId};
use fluut_topo::synth::{self, Tri, extrude, filleted, pocket_block};

/// A new project with the mesh imported, a Setup, and a toolpath of `kind`
/// selected. The toolpath's id.
pub(super) fn with_mesh(
    h: &mut Harness<'static, State>,
    name: &str,
    t: &[Tri],
    kind: ToolpathTypeId,
) -> String {
    let d = temp(name);
    std::fs::write(d.join("part.stl"), synth::stl(t)).unwrap();
    app(h).jobs.new_project(
        d.join("p"),
        DisplayUnit::Mm,
        fluut_core::ops::MACHINE_THREE_AXIS,
    );
    settle(h);
    app(h).jobs.import_model(d.join("part.stl"));
    settle(h);
    app(h).jobs.add_setup(SetupKind::ThreeAxis, None);
    settle(h);
    app(h).jobs.add_toolpath("s1", kind);
    settle(h);
    let Selection::Toolpath(id) = app(h).ui.selection.clone() else {
        panic!("the new toolpath is selected");
    };
    app(h).ui.inspector_tab = 1;
    h.run_steps(3);
    id
}

fn scene(h: &mut Harness<'static, State>) -> std::sync::Arc<SetupScene> {
    snapshot(h).scenes["s1"].clone()
}

/// The middles of the triangles of face `i`.
fn middles(s: &SetupScene, i: usize) -> Vec<[f32; 3]> {
    let [a, b] = s.mesh.ranges[i];
    s.mesh.positions[a as usize..b as usize]
        .chunks(3)
        .map(|t| std::array::from_fn(|k| (t[0][k] + t[1][k] + t[2][k]) / 3.0))
        .collect()
}

/// The top of a mesh: its flat face with the highest triangles.
fn top(s: &SetupScene) -> usize {
    let z = |i: &usize| {
        let m = middles(s, *i);
        m.iter().map(|p| p[2]).fold(f32::INFINITY, f32::min)
    };
    (0..s.faces.len())
        .max_by(|a, b| z(a).total_cmp(&z(b)))
        .unwrap()
}

#[test]
fn the_faces_of_a_mesh_are_picked_whole() {
    let mut h = harness();
    h.step();
    let id = with_mesh(
        &mut h,
        "mesh_pick",
        &pocket_block(),
        ToolpathTypeId::Pocket2d,
    );
    let s = scene(&mut h);
    // Eleven faces, not forty-four triangles, each drawn in one piece.
    assert_eq!(s.faces.len(), 11);
    assert_eq!(s.face_kinds, [FaceKind::Plane; 11]);
    assert_eq!(s.mesh.ranges.len(), 11);
    let n: usize = (0..11).map(|i| middles(&s, i).len()).sum();
    assert_eq!(n, s.mesh.indices.len() / 3);
    let floor = (0..11)
        .find(|&i| s.face_dirs[i] == Some([0.0, 0.0, 1.0]) && i != top(&s))
        .unwrap();
    let sel = Sel::Face(s.faces[floor].clone());
    h.get_all_by_label("Pick").next().unwrap().click();
    h.run_steps(2);
    click_entity(&mut h, &sel);
    h.get_by_label("1 selected");
    h.get_by_label(&s.faces[floor]);
    // Both triangles of the floor light up, as one face.
    let snap = snapshot(&mut h);
    let pick = app(&mut h).ui.pick.clone();
    let lit = highlight(&snap, &s, &Selection::Toolpath(id.clone()), pick.as_ref());
    assert_eq!(lit.faces, [floor as u32]);
    assert_eq!(selected(&snap, &id, "geometry.drive_faces"), [sel]);
    h.get_by_label("Done").click();
    h.run_steps(2);
    app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
    settle(&mut h);
    let snap = snapshot(&mut h);
    assert!(snap.paths.contains_key(&id), "{:?}", snap.diagnostics(&id));
}

#[test]
fn fields_take_the_flats_of_a_mesh_where_they_take_planes() {
    let mut h = harness();
    h.step();
    let block = extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0);
    let id = with_mesh(&mut h, "mesh_filter", &block, ToolpathTypeId::Contour2d);
    let (s, snap) = (scene(&mut h), snapshot(&mut h));
    assert_eq!(s.faces.len(), 7);
    let round = s
        .face_kinds
        .iter()
        .position(|k| *k == FaceKind::Other)
        .unwrap();
    let (round, flat) = (
        Sel::Face(s.faces[round].clone()),
        Sel::Face(s.faces[top(&s)].clone()),
    );
    let curves = PickMode::new(ToolpathTypeId::Contour2d, &id, "geometry.drive_curves");
    assert!(curves.accepts(&snap, &flat) && !curves.accepts(&snap, &round));
    let faces = PickMode::new(ToolpathTypeId::Contour2d, &id, "geometry.drive_faces");
    assert!(faces.accepts(&snap, &flat) && faces.accepts(&snap, &round));
    // An edge of a mesh offers the rest of the border of its face.
    let mut curves = curves;
    let ring = &s.edge_loops[0];
    assert_eq!(ring.len(), 4, "the top or the bottom");
    let edge = Sel::Edge(s.edge_ids[ring[0] as usize].clone());
    assert!(curves.hit(&snap, &edge).is_some());
    assert_eq!(curves.offer.len(), 3);
    // A direction: the tool axis from the top, and not from the fillet.
    app(&mut h).ui.selection = Selection::Setup("s1".into());
    let mut axis = PickMode::for_setup("s1", SetupPick::ToolAxis);
    assert!(axis.hit(&snap, &round).is_none());
    app(&mut h).ui.pick = Some(axis);
    click_entity(&mut h, &flat);
    let o = snapshot(&mut h)
        .project
        .setup("s1")
        .unwrap()
        .orientation
        .clone();
    assert!(matches!(
        o,
        Some(Orientation::ThreeAxis { tool_axis: AxisPick::Face(ref f), .. }) if f == flat.id()
    ));
}

#[test]
fn the_pointer_finds_one_face_all_over_a_fillet() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: picking with the pointer is skipped");
        return;
    };
    h.step();
    let block = extrude(&filleted(60.0, 30.0, 20.0, 18), 40.0);
    let id = with_mesh(&mut h, "mesh_hover", &block, ToolpathTypeId::Parallel);
    let s = scene(&mut h);
    let path = "geometry.drive_faces";
    app(&mut h).ui.pick = Some(PickMode::new(ToolpathTypeId::Parallel, &id, path));
    h.run_steps(3);
    let round = s
        .face_kinds
        .iter()
        .position(|k| *k == FaceKind::Other)
        .unwrap();
    // The facets that face the camera.
    let eye = app(&mut h).view.camera.eye();
    let seen = |m: [f32; 3], i: usize, k: usize| {
        let n = s.mesh.normals[s.mesh.ranges[i][0] as usize + 3 * k];
        glam::Vec3::from(n).dot((eye - glam::Vec3::from(m)).normalize()) > 0.2
    };
    for i in [round, top(&s)] {
        let want = Some(Sel::Face(s.faces[i].clone()));
        let all = middles(&s, i).into_iter().enumerate();
        let facets: Vec<_> = all.filter(|&(k, m)| seen(m, i, k)).map(|x| x.1).collect();
        assert!(facets.len() > 1);
        for &m in &facets {
            let at = on_screen(&mut h, m);
            h.hover_at(at);
            h.run_steps(2);
            assert_eq!(app(&mut h).ui.pick.as_ref().unwrap().hover, want, "{m:?}");
        }
    }
    // A click on one facet takes the fillet.
    let facet = (0..)
        .zip(middles(&s, round))
        .find(|&(k, m)| seen(m, round, k));
    let at = on_screen(&mut h, facet.unwrap().1);
    let r = snapshot(&mut h).revision;
    h.hover_at(at);
    h.run_steps(1);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    newer(&mut h, r);
    assert_eq!(
        selected(&snapshot(&mut h), &id, path),
        [Sel::Face(s.faces[round].clone())]
    );
}
