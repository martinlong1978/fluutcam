// SPDX-License-Identifier: MIT OR Apache-2.0

//! Picking a height on the model (design D20 §3.2, #242).

use super::editing::{enter, gpu_harness, newer, pocket_on_plate};
use super::mesh_picks::with_mesh;
use super::setup_edit::on_screen;
use super::*;
use crate::viewport::Camera;
use crate::vm::height_pick::HeightRow;
use crate::vm::pick::PickMode;
use egui::accesskit::Role;
use fluut_model::edit::Edit as ModelEdit;
use fluut_model::params::{HeightRef, HeightSpec, PValue};
use fluut_model::{Sel, ToolpathTypeId};
use fluut_topo::synth::{self, Tri};

const BOTTOM: &str = "heights.bottom";

/// A step with a floor at Z 10 and a top at Z 25, and between them a face
/// that slopes; 20 deep.
fn step_with_a_slope() -> Vec<Tri> {
    let profile = [
        [0.0, 0.0],
        [60.0, 0.0],
        [60.0, 10.0],
        [40.0, 10.0],
        [30.0, 25.0],
        [0.0, 25.0],
    ];
    synth::extrude(&profile, 20.0)
}

/// The height pick's harness: the mesh with a 2D pocket, its Heights tab
/// shown.
fn on_step(h: &mut Harness<'static, State>, name: &str) -> String {
    let id = with_mesh(h, name, &step_with_a_slope(), ToolpathTypeId::Pocket2d);
    // The work frame is the model's, so that the numbers here are the mesh's.
    setup(h, "zero", "{ method = \"point\", at = [0, 0, 0] }");
    heights_tab(h);
    // The view was fitted before the model moved.
    let scene = snapshot(h).scenes["s1"].clone();
    app(h).view.camera = Camera::fit(scene.bounds.as_ref());
    h.run_steps(2);
    id
}

fn setup(h: &mut Harness<'static, State>, key: &str, value: &str) {
    let r = snapshot(h).revision;
    let edit = ModelEdit::set_setup_field("s1", key, Some(value));
    app(h).jobs.edit(crate::jobs::Edit::Model(edit));
    newer(h, r);
}

fn heights_tab(h: &mut Harness<'static, State>) {
    let i = fluut_model::Group::ALL
        .iter()
        .position(|g| g.key() == "heights")
        .unwrap();
    app(h).ui.inspector_tab = i;
    h.run_steps(3);
}

/// The value of the row `field` of `id`.
fn row(h: &mut Harness<'static, State>, id: &str, field: &str) -> Option<HeightSpec> {
    let s = snapshot(h);
    match s.project.toolpath(id).unwrap().1.params.get(field) {
        Some(PValue::Height(x)) => Some(x.clone()),
        _ => None,
    }
}

/// The Z that the calculation has for what the row is tied to.
fn tied_z(h: &mut Harness<'static, State>, id: &str, field: &str) -> f64 {
    snapshot(h).tied[id][field]
}

fn start(h: &mut Harness<'static, State>, id: &str, row: HeightRow) {
    let mode = PickMode::for_height(ToolpathTypeId::Pocket2d, id, row);
    app(h).ui.pick = Some(mode);
    h.run_steps(3);
}

/// The corner of the model at `at` in the work frame.
fn corner_at(h: &mut Harness<'static, State>, at: [f32; 3]) -> Sel {
    let s = snapshot(h);
    let source = &s.pick_sources["s1"];
    let far = |a: [f32; 3]| (0..3).map(|i| (a[i] - at[i]).abs()).sum::<f32>();
    let c = source
        .corners
        .iter()
        .min_by(|a, b| far(a.at).total_cmp(&far(b.at)))
        .unwrap();
    assert!(far(c.at) < 0.1, "{at:?}: {:?}", c.at);
    Sel::Vertex(c.id.clone())
}

#[test]
fn a_row_is_picked_from_its_button_and_undone_in_one_step() {
    let mut h = harness();
    h.step();
    let id = pocket_on_plate(&mut h);
    heights_tab(&mut h);
    // A Pick for each row, in the order of the inspector.
    let picks = h.get_all_by_role_and_label(Role::Button, "Pick").count();
    assert_eq!(picks, 5);
    let last = h.get_all_by_role_and_label(Role::Button, "Pick").last();
    last.unwrap().click();
    h.run_steps(3);
    let mode = app(&mut h).ui.pick.clone().unwrap();
    assert_eq!(mode.path, BOTTOM);
    h.get_by_label_contains("Bottom of \"");
    // The top of the plate: a level face.
    let snap = snapshot(&mut h);
    let source = &snap.pick_sources["s1"];
    let scene = &snap.scenes["s1"];
    let (face, z) = (scene.faces.iter())
        .filter_map(|f| {
            let sel = Sel::Face(f.clone());
            source.height(&sel).ok().map(|z| (sel, z))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    super::editing::click_entity(&mut h, &face);
    assert!(app(&mut h).ui.pick.is_none(), "a click ends the pick");
    let tied = row(&mut h, &id, BOTTOM).unwrap();
    assert_eq!((tied.pick(), tied.offset()), (Some(&face), 0.0));
    // The number that was shown is the number that the calculation uses.
    assert_eq!(tied_z(&mut h, &id, BOTTOM), z);
    assert_eq!(snapshot(&mut h).heights[&id][BOTTOM], z);
    h.get_by_label(&format!("Z {z:.3}"));
    // One undo step.
    h.get_by_label("Undo").click();
    settle(&mut h);
    assert_eq!(row(&mut h, &id, BOTTOM), None);
}

#[test]
fn only_what_has_one_height_is_taken_and_the_rest_says_why() {
    let mut h = harness();
    h.step();
    let id = on_step(&mut h, "height_refused");
    start(&mut h, &id, HeightRow::Bottom);
    let snap = snapshot(&mut h);
    let scene = snap.scenes["s1"].clone();
    let source = snap.pick_sources["s1"].clone();
    let slope = (scene.faces.iter().enumerate())
        .find(|(i, _)| scene.face_dirs[*i].is_some_and(|n| n[0] > 0.1 && n[2] > 0.1))
        .map(|(_, f)| Sel::Face(f.clone()))
        .unwrap();
    let mode = app(&mut h).ui.pick.as_mut().unwrap();
    assert!(!mode.accepts(&snap, &slope), "it does not light up");
    assert!(mode.hit(&snap, &slope).is_none());
    assert_eq!(
        mode.refused.as_deref(),
        Some(
            "This face runs from Z 10.000 to Z 25.000, so it has no single height. Click one \
             of its corners."
        )
    );
    h.run_steps(3);
    h.get_by_label_contains("This face runs from Z 10.000");
    // Every edge and corner: the number of the calculation, or none.
    for e in &scene.edge_ids {
        let sel = Sel::Edge(e.clone());
        let mode = app(&mut h).ui.pick.as_mut().unwrap();
        assert_eq!(mode.accepts(&snap, &sel), source.height(&sel).is_ok());
    }
    assert!(source.corners.len() >= 12);
    // A corner of the slope has its own height.
    let top = corner_at(&mut h, [30.0, 0.0, 25.0]);
    super::editing::click_entity(&mut h, &top);
    assert_eq!(tied_z(&mut h, &id, BOTTOM), 25.0);
    let shown = h.get_by_role_and_label(Role::ComboBox, "Bottom").value();
    assert_eq!(shown.as_deref(), Some("Corner at Z 25.000"));
}

#[test]
fn a_turned_setup_has_its_own_heights() {
    let mut h = harness();
    h.step();
    let id = on_step(&mut h, "height_turned");
    let turned = "{ tool_axis = \"+X\", x_axis = \"+Y\" }";
    setup(&mut h, "orientation", turned);
    heights_tab(&mut h);
    start(&mut h, &id, HeightRow::Top);
    let snap = snapshot(&mut h);
    let scene = &snap.scenes["s1"];
    let source = &snap.pick_sources["s1"];
    // The face at X 60 of the model is the highest level face here.
    let (face, z) = (scene.faces.iter())
        .filter_map(|f| {
            let sel = Sel::Face(f.clone());
            source.height(&sel).ok().map(|z| (sel, z))
        })
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap();
    super::editing::click_entity(&mut h, &face);
    assert_eq!(tied_z(&mut h, &id, "heights.top"), z);
    // The face at X 60 of the model, whose X is Z here, and in the number of
    // the calculation.
    assert_eq!(z, 60.0);
    // An edge and a corner too: this is a mesh, turned.
    let snap = snapshot(&mut h);
    let source = snap.pick_sources["s1"].clone();
    let lowest = |sels: Vec<Sel>| {
        (sels.into_iter())
            .filter_map(|sel| source.height(&sel).ok().map(|z| (sel, z)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
    };
    let edges = snap.scenes["s1"].edge_ids.iter();
    let corners = source.corners.iter();
    for (sel, z) in [
        lowest(edges.map(|e| Sel::Edge(e.clone())).collect()),
        lowest(corners.map(|c| Sel::Vertex(c.id.clone())).collect()),
    ] {
        start(&mut h, &id, HeightRow::Bottom);
        super::editing::click_entity(&mut h, &sel);
        assert_eq!(tied_z(&mut h, &id, BOTTOM), z, "{sel:?}");
        assert_eq!(z, 0.0, "{sel:?}");
    }
}

#[test]
fn esc_cancel_done_and_a_typed_number_end_the_pick() {
    let mut h = harness();
    h.step();
    let id = on_step(&mut h, "height_typed");
    let r = snapshot(&mut h).revision;
    start(&mut h, &id, HeightRow::Bottom);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
    start(&mut h, &id, HeightRow::Bottom);
    // The ribbon has a Cancel too, which is greyed out: nothing runs.
    h.get_all_by_role_and_label(Role::Button, "Cancel")
        .find(|n| !n.accesskit_node().is_disabled())
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
    start(&mut h, &id, HeightRow::Bottom);
    h.get_by_label("Done").click();
    h.run_steps(3);
    assert!(app(&mut h).ui.pick.is_none());
    assert_eq!(snapshot(&mut h).revision, r, "none changed a thing");
    // A typed number is a number from Model top, with no tie.
    start(&mut h, &id, HeightRow::Bottom);
    enter(&mut h, "or type Z", "12.5");
    settle(&mut h);
    assert!(app(&mut h).ui.pick.is_none());
    let x = row(&mut h, &id, BOTTOM).unwrap();
    assert_eq!((x.named(), x.offset()), (Some("model_top"), -12.5));
    assert_eq!(snapshot(&mut h).heights[&id][BOTTOM], 12.5);
    // What is no number keeps the pick open.
    start(&mut h, &id, HeightRow::Bottom);
    enter(&mut h, "or type Z", "deep");
    assert!(app(&mut h).ui.pick.is_some());
    h.get_by_label_contains("deep");
}

#[test]
fn use_the_number_only_and_reset_untie_a_row() {
    let mut h = harness();
    h.step();
    let id = on_step(&mut h, "height_number");
    start(&mut h, &id, HeightRow::Bottom);
    let floor = corner_at(&mut h, [60.0, 0.0, 10.0]);
    super::editing::click_entity(&mut h, &floor);
    h.get_by_label("More commands for Bottom").click();
    h.run_steps(3);
    let r = snapshot(&mut h).revision;
    super::editing::click_menu(&mut h, "Use the number only: Bottom");
    newer(&mut h, r);
    let x = row(&mut h, &id, BOTTOM).unwrap();
    assert_eq!((x.named(), x.offset()), (Some("model_top"), -15.0));
    assert_eq!(snapshot(&mut h).heights[&id][BOTTOM], 10.0);
    h.get_by_label("More commands for Bottom").click();
    h.run_steps(3);
    // Nothing is tied now.
    let use_it = h.get_by_role_and_label(Role::Button, "Use the number only: Bottom");
    assert!(use_it.accesskit_node().is_disabled());
    let r = snapshot(&mut h).revision;
    super::editing::click_menu(&mut h, "Reset height: Bottom");
    newer(&mut h, r);
    assert_eq!(row(&mut h, &id, BOTTOM), None);
}

#[test]
fn show_on_the_model_draws_the_line_and_esc_ends_it() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: the line is not drawn");
        return;
    };
    h.step();
    let id = on_step(&mut h, "height_shown");
    h.get_by_label("More commands for Start depth").click();
    h.run_steps(3);
    super::editing::click_menu(&mut h, "Show on the model: Start depth");
    h.run_steps(3);
    assert_eq!(
        app(&mut h).ui.display.height,
        Some((id.clone(), HeightRow::Top))
    );
    let z = snapshot(&mut h).heights[&id]["heights.top"] as f32;
    let line = app(&mut h).view.height_points().to_vec();
    assert!(
        !line.is_empty() && line.iter().all(|p| p[2] == z),
        "{z}: {line:?}"
    );
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(app(&mut h).ui.display.height.is_none());
    assert!(app(&mut h).view.height_points().is_empty());
}

fn click_at(h: &mut Harness<'static, State>, at: egui::Pos2) {
    h.hover_at(at);
    h.run_steps(2);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(2);
}

#[test]
fn a_click_on_a_face_an_edge_and_a_corner() {
    let Some(mut h) = gpu_harness() else {
        eprintln!("no wgpu adapter: picking with the pointer is skipped");
        return;
    };
    h.step();
    let id = on_step(&mut h, "height_clicks");
    // The floor face, the middle of its front edge, and one of its corners:
    // all clear of the banner, which is over the top of the view.
    let targets: [([f32; 3], f64, &str); 3] = [
        ([50.0, 10.0, 10.0], 10.0, "f-"),
        ([50.0, 0.0, 10.0], 10.0, "e-"),
        ([60.0, 0.0, 10.0], 10.0, "v-"),
    ];
    for (point, z, kind) in targets {
        start(&mut h, &id, HeightRow::Bottom);
        let at = on_screen(&mut h, point);
        h.hover_at(at);
        h.run_steps(3);
        let mode = app(&mut h).ui.pick.clone().unwrap();
        let hit = mode
            .height
            .unwrap()
            .hover
            .unwrap_or_else(|| panic!("{kind}"));
        assert!(hit.sel.id().starts_with(kind), "{kind}: {hit:?}");
        assert_eq!(hit.z, z, "{kind}");
        let line = app(&mut h).view.height_points().to_vec();
        assert!(!line.is_empty(), "{kind}");
        assert!(line.iter().all(|p| p[2] == z as f32), "{kind}: {line:?}");
        let r = snapshot(&mut h).revision;
        click_at(&mut h, at);
        newer(&mut h, r);
        assert!(app(&mut h).ui.pick.is_none(), "{kind}");
        let x = row(&mut h, &id, BOTTOM).unwrap();
        assert_eq!(x.reference, HeightRef::Pick(hit.sel.clone()), "{kind}");
        // The number shown is the number that the calculation uses.
        assert_eq!(tied_z(&mut h, &id, BOTTOM), hit.z, "{kind}");
    }
}

#[test]
fn a_chain_at_several_heights_offers_the_pick() {
    let mut h = harness();
    h.step();
    let id = on_step(&mut h, "height_chain");
    // The border of the sloping face.
    let snap = snapshot(&mut h);
    let scene = snap.scenes["s1"].clone();
    let source = snap.pick_sources["s1"].clone();
    let ring = (scene.edge_loops.iter())
        .find(|l| {
            let z: Vec<f64> = (l.iter())
                .filter_map(|i| {
                    let sel = Sel::Edge(scene.edge_ids[*i as usize].clone());
                    source.height(&sel).ok()
                })
                .collect();
            l.len() == 4 && z.contains(&10.0) && z.contains(&25.0)
        })
        .unwrap();
    let edges: Vec<Sel> = (ring.iter())
        .map(|i| Sel::Edge(scene.edge_ids[*i as usize].clone()))
        .collect();
    let edit = crate::change::select(&id, "geometry.drive_curves", edges, Vec::new());
    app(&mut h).jobs.edit(edit);
    app(&mut h).jobs.calculate(crate::jobs::CalcTargets::All);
    settle(&mut h);
    let d = snapshot(&mut h).diagnostics(&id).to_vec();
    assert!(
        d.iter().any(|d| d.code == "cam.geometry.chain_heights"),
        "{d:?}"
    );
    h.get_by_label("Pick height: Bottom").click();
    h.run_steps(3);
    assert_eq!(app(&mut h).ui.pick.clone().unwrap().path, BOTTOM);
}
