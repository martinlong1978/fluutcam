// SPDX-License-Identifier: MIT OR Apache-2.0

//! Toolpaths on the picked faces of a mesh (D03 §1.2, CH-06): one id stands
//! for a region of triangles, and 2-D and 3-D types cut what they would cut
//! on the face of an exact body.

mod support;

use fluut_cam::Generated;
use fluut_cam::drive::{curve_pieces, faces, floor_regions};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, face_id};
use fluut_geom::{Affine, Point3, Surface};
use fluut_model::Sel;
use fluut_topo::BrepBody;
use fluut_topo::synth::{self, Tri, arc, extrude, filleted, pocket_block, upright};
use support::finish::{assert_no_gouge, brep, codes, cut_points, run, tool, tp};

fn geometry(t: &[Tri]) -> SetupGeometry {
    let bodies = fluut_topo::mesh::to_breps(&synth::mesh(t))
        .into_iter()
        .enumerate()
        .map(|(i, mut b)| {
            fluut_topo::pcurve::compute(&mut b);
            SetupBody {
                id: format!("b-{}", i + 1),
                geom: BodyGeom::Brep(b),
            }
        })
        .collect();
    SetupGeometry { bodies }
}

/// The ids of the picks whose triangles all pass `f`, by their corners.
fn ids(g: &SetupGeometry, f: impl Fn(Point3) -> bool) -> Vec<String> {
    let b = brep(g);
    b.pick_faces()
        .filter(|p| p.faces.iter().all(|&i| corners(b, i).into_iter().all(&f)))
        .map(|p| face_id("b-1", p.id))
        .collect()
}

fn corners(b: &BrepBody, f: u32) -> Vec<Point3> {
    let l = b.faces[f as usize].loops[0];
    b.loops[l as usize]
        .coedges
        .iter()
        .map(|&c| b.vertices[b.coedge_ends(c).0 as usize].p)
        .collect()
}

fn one(g: &SetupGeometry, f: impl Fn(Point3) -> bool) -> String {
    let v = ids(g, f);
    assert_eq!(v.len(), 1, "{v:?}");
    v[0].clone()
}

fn drive(id: &str) -> String {
    format!("[geometry]\ndrive_faces = [{{ face = \"{id}\" }}]\n")
}

/// X and Y bounds of the cuts.
fn extent(r: &Generated) -> [f64; 4] {
    let p = cut_points(r);
    assert!(!p.is_empty());
    let f = |v: fn(&Point3) -> f64| {
        p.iter()
            .map(v)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), x| {
                (lo.min(x), hi.max(x))
            })
    };
    let (x, y) = (f(|p| p.x()), f(|p| p.y()));
    [x.0, y.0, x.1, y.1]
}

#[test]
fn a_pocket_floor_is_one_pick_and_one_region() {
    let g = geometry(&pocket_block());
    let floor = one(&g, |p| p.z() == 12.0);
    let sel = [Sel::Face(floor.clone())];
    let f = faces(&g, &sel, &[], "geometry.drive_faces").unwrap();
    assert_eq!(f.len(), 2);
    assert!(f.iter().all(|x| x.2 == floor));
    let r = floor_regions(&g, &sel, &[], 1e-3).unwrap();
    assert_eq!(r.len(), 1);
    assert_eq!(r[0].0.loops.len(), 1);
    assert_eq!(r[0].0.loops[0].verts.len(), 4);
    assert_eq!(r[0].0.area(), 600.0);
    assert_eq!((r[0].1.lo, r[0].1.hi), (12.0, 12.0));
    // The top is a frame: its outline and the pocket's as a hole.
    let top = [Sel::Face(one(&g, |p| p.z() == 20.0))];
    let r = floor_regions(&g, &top, &[], 1e-3).unwrap();
    assert_eq!(r[0].0.loops.len(), 2);
    assert_eq!(r[0].0.area(), 1800.0);
    // Left out, it takes every one of its triangles with it.
    let body = [Sel::Body("b-1".into())];
    let all = faces(&g, &body, &[], "").unwrap().len();
    assert_eq!(faces(&g, &body, &top, "").unwrap().len(), all - 16);
}

#[test]
fn a_pocket_is_cleared_from_its_picked_floor() {
    let g = geometry(&pocket_block());
    let floor = one(&g, |p| p.z() == 12.0);
    for (kind, extra) in [("pocket_2d", "step_down = 4\n"), ("horizontal", "")] {
        let t = tp(
            kind,
            "f6",
            &format!("{}[passes]\nstepover = 2\n{extra}", drive(&floor)),
        );
        let r = run(&g, &t);
        // The pocket less the tool radius, to its walls and no farther.
        let e = extent(&r);
        for (a, b) in e.iter().zip([18.0, 13.0, 42.0, 27.0]) {
            assert!((a - b).abs() < 0.02, "{kind}: {e:?}");
        }
        // Touching two walls in a corner is no gouge: check a thinner tool.
        let mut thin = tool("f6");
        thin.diameter -= 0.02;
        assert_no_gouge(&g, &r, &thin, 0.0, 1e-6);
    }
}

#[test]
fn a_contour_goes_once_round_a_meshed_bar() {
    let mut p = arc([0.0, 0.0], 10.0, 0.0, 360.0, 36);
    p.pop();
    let g = geometry(&upright(&extrude(&p, 15.0)));
    // The round wall is the one pick that is neither end.
    let b = brep(&g);
    let wall = b
        .pick_faces()
        .find(|f| b.pick_surface(f).is_none())
        .unwrap();
    assert_eq!(wall.faces.len(), 72);
    let id = face_id("b-1", wall.id);
    let t = tp(
        "contour_2d",
        "f6",
        &format!("{}[passes]\nstep_down = 20\n", drive(&id)),
    );
    let r = run(&g, &t);
    for p in cut_points(&r) {
        let d = libm::hypot(p.x(), p.y());
        assert!(d > 12.9 && d < 13.1, "{p:?}");
    }
    // A side on its edge is no wall, and a round face no floor.
    let end = one(&g, |p| p.z() == 15.0);
    for (kind, id) in [("contour_2d", &end), ("pocket_2d", &id)] {
        let t = tp(kind, "f6", &drive(id));
        assert!(codes(&g, &t).contains(&"param.geometry.drive_faces.kind".to_owned()));
    }
}

#[test]
fn a_finishing_pass_stays_on_the_picked_fillet() {
    // A block whose long edge at X 60 is rounded with radius 8.
    let g = geometry(&extrude(&filleted(60.0, 30.0, 8.0, 18), 40.0));
    let b = brep(&g);
    let fillet = b
        .pick_faces()
        .find(|f| b.pick_surface(f).is_none())
        .unwrap();
    assert_eq!(fillet.faces.len(), 36);
    let t = tp(
        "parallel",
        "b6",
        &format!(
            "{}[passes]\nstepover = 1\n",
            drive(&face_id("b-1", fillet.id))
        ),
    );
    let r = run(&g, &t);
    let e = extent(&r);
    // From where the fillet leaves the top to the side of the block.
    assert!(e[0] > 51.9 && e[2] > 59.0 && e[2] < 63.1, "{e:?}");
    assert_no_gouge(&g, &r, &tool("b6"), 0.0, 0.02);
}

#[test]
fn a_mirrored_mesh_keeps_its_picks() {
    let g = geometry(&pocket_block());
    let floor = one(&g, |p| p.z() == 12.0);
    let m = SetupGeometry::transformed(&g.bodies, &Affine::scale(-1.0, 1.0, 1.0)).unwrap();
    let (b, p) = m.face(&floor).unwrap();
    let (s, sense) = b.pick_surface(&p).unwrap();
    let Surface::Plane { frame } = &*s else {
        panic!()
    };
    assert_eq!((frame.z.get().z(), sense), (1.0, true));
    let sel = [Sel::Face(floor.clone())];
    let r = floor_regions(&m, &sel, &[], 1e-3).unwrap();
    assert_eq!(r[0].0.area(), 600.0);
    let t = tp(
        "horizontal",
        "f6",
        &format!("{}[passes]\nstepover = 2\n", drive(&floor)),
    );
    let e = extent(&run(&m, &t));
    assert!((e[0] + 42.0).abs() < 0.02 && (e[2] + 18.0).abs() < 0.02);
}

#[test]
fn the_border_of_a_picked_face_is_a_curve() {
    let g = geometry(&pocket_block());
    let top = Sel::Face(one(&g, |p| p.z() == 20.0));
    let floor = Sel::Face(one(&g, |p| p.z() == 12.0));
    let field = "geometry.drive_curves";
    let n = |s: Sel| {
        let p = curve_pieces(&g, &[s], 1e-3, field).unwrap();
        p.iter().map(|p| p.segs.len()).collect::<Vec<_>>()
    };
    assert_eq!(n(top), [4, 4]);
    assert_eq!(n(floor), [4]);
    // A body gives its horizontal faces: bottom, top with its hole, floor.
    assert_eq!(n(Sel::Body("b-1".into())).len(), 4);
}
