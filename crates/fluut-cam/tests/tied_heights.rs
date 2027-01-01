// SPDX-License-Identifier: MIT OR Apache-2.0

//! The height of a picked face, edge or corner (design D20 §4.3): what is
//! level, within which bound, and which point counts.

mod support;

use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry, edge_id, face_id, vertex_id};
use fluut_cam::level::{NoHeight, WITHIN, height};
use fluut_geom::{Affine, Point3, Surface, Vec3};
use fluut_model::params::Sel;
use fluut_model::project::Toolpath;
use fluut_path::Segment;
use fluut_topo::BrepBody;
use fluut_topo::mesh::to_breps;
use fluut_topo::synth;
use glam::{DMat3, DVec3};
use std::collections::BTreeMap;
use std::sync::Arc;
use support::cam::{Stock, input_of, load, run_err, tool, tp, wire, wire_circle};
use support::step::{self, Profile, Writer};

fn brep(b: &SetupBody) -> &BrepBody {
    match &b.geom {
        BodyGeom::Brep(b) => b,
        BodyGeom::Wire(_) => panic!("a drawing"),
    }
}

/// A box of 40 × 30 × 10 mm from the origin, as an exact body or a mesh.
fn blocks() -> [SetupGeometry; 2] {
    let mut w = Writer::new([0.0; 3]);
    let p = Profile::rect(0.0, 0.0, 40.0, 30.0);
    w.walls(&p, 0.0, 10.0, true);
    w.cap(&p, &[], 0.0, false);
    w.cap(&p, &[], 10.0, true);
    let exact = load(&w.finish("block"));
    [exact, mesh(&synth::cuboid([0.0; 3], [40.0, 30.0, 10.0]))]
}

fn mesh(t: &[synth::Tri]) -> SetupGeometry {
    let bodies = to_breps(&synth::mesh(t)).into_iter().enumerate();
    SetupGeometry {
        bodies: bodies
            .map(|(i, b)| SetupBody {
                id: format!("b-{}", i + 1),
                geom: BodyGeom::Brep(b),
            })
            .collect(),
    }
}

/// Lifts X 40 by `dz`, and the whole part by 3 mm.
fn sheared(dz: f64) -> Affine {
    let m = DMat3::from_cols(DVec3::new(1.0, 0.0, dz / 40.0), DVec3::Y, DVec3::Z);
    Affine::from_mat3_translation(m, Vec3::new(5.0, 6.0, 3.0))
}

/// The pick of the one face whose corners all pass `f`.
fn face_where(b: &SetupBody, f: impl Fn(Point3) -> bool) -> Sel {
    let x = brep(b);
    let corner = |e: u32| {
        let e = &x.edges[x.coedges[e as usize].edge as usize];
        [e.v0, e.v1].map(|v| x.vertices[v as usize].p)
    };
    let all = |i: &u32| {
        let loops = &x.faces[*i as usize].loops;
        let mut ends = loops
            .iter()
            .flat_map(|&l| x.loops[l as usize].coedges.iter().flat_map(|c| corner(*c)));
        ends.all(&f)
    };
    let mut ids: Vec<u32> = (0..x.faces.len() as u32)
        .filter(all)
        .map(|i| x.pick_id(i))
        .collect();
    ids.dedup();
    assert_eq!(ids.len(), 1);
    Sel::Face(face_id(&b.id, ids[0]))
}

/// The pick of the one edge between `p` and `q`.
fn edge_between(b: &SetupBody, p: [f64; 3], q: [f64; 3]) -> Sel {
    let x = brep(b);
    let at = |v: u32, p: [f64; 3]| {
        let d = x.vertices[v as usize].p;
        d.distance(Point3::new(p[0], p[1], p[2])) < 1e-6
    };
    let found: Vec<u32> = (0u32..)
        .zip(&x.edges)
        .filter(|(_, e)| (at(e.v0, p) && at(e.v1, q)) || (at(e.v0, q) && at(e.v1, p)))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(found.len(), 1);
    Sel::Edge(edge_id(&b.id, found[0]))
}

#[test]
fn a_pick_is_level_within_a_hundredth_and_its_highest_point_counts() {
    for g in blocks() {
        let b = &g.bodies[0];
        let top = face_where(b, |p| p.z() > 9.0);
        let edge = edge_between(b, [0.0, 0.0, 10.0], [40.0, 0.0, 10.0]);
        for pick in [&top, &edge] {
            assert_eq!(height(&g.bodies, pick, &sheared(0.0)), Ok(13.0));
            for dz in [0.009, -0.009] {
                let z = height(&g.bodies, pick, &sheared(dz)).unwrap();
                let want = 13.0 + f64::max(dz, 0.0);
                assert!((z - want).abs() < 1e-9, "{pick:?} {dz}: {z}");
            }
            for dz in [0.011, -0.011, 5.0] {
                let Err(NoHeight::Slopes(z)) = height(&g.bodies, pick, &sheared(dz)) else {
                    panic!("{pick:?} is level at {dz}");
                };
                assert!((z.hi - z.lo - dz.abs()).abs() < 1e-9, "{z:?}");
            }
        }
        // The edge across the slope stays level, and every corner has its Z.
        let across = edge_between(b, [40.0, 0.0, 10.0], [40.0, 30.0, 10.0]);
        let z = height(&g.bodies, &across, &sheared(5.0)).unwrap();
        assert!((z - 18.0).abs() < 1e-9, "{z}");
        let x = brep(b);
        for (v, p) in (0u32..).zip(&x.vertices) {
            let pick = Sel::Vertex(vertex_id(&b.id, x.corner_id(v)));
            let z = height(&g.bodies, &pick, &sheared(5.0)).unwrap();
            let want = p.p.z() + p.p.x() / 8.0 + 3.0;
            assert!((z - want).abs() < 1e-9, "{z} {want}");
        }
    }
    assert_eq!(WITHIN, 0.01);
}

#[test]
fn an_upright_face_and_an_upright_edge_have_no_height() {
    for g in blocks() {
        let b = &g.bodies[0];
        let wall = face_where(b, |p| p.x() < 1.0);
        let post = edge_between(b, [0.0; 3], [0.0, 0.0, 10.0]);
        for pick in [wall, post] {
            let Err(NoHeight::Slopes(z)) = height(&g.bodies, &pick, &Affine::identity()) else {
                panic!("{pick:?}");
            };
            assert_eq!((z.lo, z.hi), (0.0, 10.0), "{pick:?}");
        }
    }
}

#[test]
fn a_dome_with_a_level_rim_has_no_height() {
    let g = load(&step::dome([0.0; 3]));
    let b = &g.bodies[0];
    let x = brep(b);
    let mut rims = 0;
    for (i, f) in (0u32..).zip(&x.faces) {
        if !matches!(x.surfaces[f.surface as usize], Surface::Sphere { .. }) {
            continue;
        }
        let pick = Sel::Face(face_id(&b.id, i));
        assert!(
            matches!(
                height(&g.bodies, &pick, &Affine::identity()),
                Err(NoHeight::Slopes(_))
            ),
            "{pick:?}"
        );
        for &l in &f.loops {
            for &c in &x.loops[l as usize].coedges {
                let e = x.coedges[c as usize].edge;
                let p = x.edge_points(e, 0.01);
                if p.iter().all(|q| (q.z() - p[0].z()).abs() < 1e-9) {
                    let pick = Sel::Edge(edge_id(&b.id, e));
                    let z = height(&g.bodies, &pick, &Affine::identity()).unwrap();
                    assert!((z - p[0].z()).abs() < 1e-9);
                    rims += 1;
                }
            }
        }
    }
    assert!(rims > 0, "the dome has no level rim");
}

#[test]
fn a_curve_of_a_drawing_has_the_height_it_lies_at() {
    let g = wire_circle(10.0, 5.0, 4.0, 3.0);
    let pick = |g: &SetupGeometry| Sel::Edge(edge_id(&g.bodies[0].id, 0));
    let up = Affine::translation(Vec3::new(0.0, 0.0, -1.5));
    assert_eq!(height(&g.bodies, &pick(&g), &up), Ok(2.5));
    let g = wire(&[[0.0, 0.0, 1.0], [10.0, 0.0, 2.0]]);
    assert!(matches!(
        height(&g.bodies, &pick(&g), &up),
        Err(NoHeight::Slopes(_))
    ));
}

#[test]
fn what_is_in_no_body_has_no_height() {
    let to = Affine::identity();
    for g in blocks() {
        let id = &g.bodies[0].id;
        for pick in [
            Sel::Face(face_id(id, 999)),
            Sel::Edge(edge_id(id, 999)),
            Sel::Vertex(vertex_id(id, 999)),
            Sel::Face("f-none.0".into()),
            Sel::Vertex("v-none.0".into()),
            // The prefix does not fit the kind.
            Sel::Vertex(face_id(id, 0)),
            Sel::Face("nonsense".into()),
            Sel::Body(id.clone()),
            Sel::Artwork("a1".into()),
        ] {
            assert_eq!(
                height(&g.bodies, &pick, &to),
                Err(NoHeight::Missing),
                "{pick:?}"
            );
        }
    }
}

/// A 40 × 40 × 20 block with a Ø5 hole at its middle, whose cylinder ends at
/// Z 8 and its cone at Z 5.5.
fn drilled() -> SetupGeometry {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 40.0, 40.0);
    let hole = Profile::circle(20.0, 20.0, 2.5);
    w.walls(&outer, 0.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&hole), 20.0, true);
    w.walls(&hole, 8.0, 20.0, false);
    w.cone_end([20.0, 20.0], 0.5, 6.0, 2.5, 8.0);
    w.cap(&Profile::circle(20.0, 20.0, 0.5), &[], 6.0, true);
    load(&w.finish("drilled"))
}

/// The bottom of every hole that `t` drills, with `z` for what `sel` names.
fn drilled_to(g: &SetupGeometry, t: &Toolpath, sel: &Sel, z: f64) -> Vec<f64> {
    let stock = Stock::new([0.0; 3], [40.0, 40.0, 20.0]);
    let tool = tool("d5");
    let mut input = input_of(g, t, &tool, stock, None);
    input.env.picked = Arc::new(BTreeMap::from([(sel.clone(), z)]));
    let r = fluut_cam::calculate(&input).unwrap();
    let segments = r.result.passes().iter().flat_map(|p| &p.segments);
    segments
        .filter_map(|s| match s {
            Segment::Cycle { cycle, .. } => Some(cycle.depth_z),
            _ => None,
        })
        .collect()
}

#[test]
fn a_hole_is_drilled_to_its_tied_bottom_and_not_to_its_cone() {
    let g = drilled();
    let b = &g.bodies[0];
    let holes = |bottom: &str| {
        tp(
            "drill",
            "d5",
            &format!(
                "[geometry]\ndrive_faces = [{{ face = \"{}\" }}, {{ face = \"{}\" }}]\n\
                 [heights]\nbottom = {bottom}\n[passes]\nto_cone_tip = true\n",
                face_id(&b.id, 7),
                face_id(&b.id, 6),
            ),
        )
    };
    let sel = Sel::Vertex(vertex_id(&b.id, 0));
    let named = drilled_to(&g, &holes("{ ref = \"selection\" }"), &sel, 11.0);
    assert!(
        named.len() == 1 && (named[0] - 5.5).abs() < 1e-6,
        "{named:?}"
    );
    let tied = format!("{{ ref = {{ vertex = \"{}\" }}, offset = -0.5 }}", sel.id());
    assert_eq!(drilled_to(&g, &holes(&tied), &sel, 11.0), [10.5]);
}

/// Without a height for its pick no toolpath is calculated, whoever asks.
#[test]
fn a_pick_without_a_height_is_an_error_and_never_zero() {
    let g = drilled();
    let b = &g.bodies[0];
    let bottom = format!(
        "[heights]\nbottom = {{ ref = {{ face = \"{}\" }} }}",
        face_id(&b.id, 4)
    );
    let t = tp("face", "f6", &bottom);
    let stock = Stock::new([0.0; 3], [40.0, 40.0, 20.0]);
    assert_eq!(run_err(&g, &t, stock), ["model.pick.missing"]);
    let tool = tool("f6");
    let mut input = input_of(&g, &t, &tool, stock, None);
    let sel = Sel::Face(face_id(&b.id, 4));
    for z in [f64::NAN, f64::NEG_INFINITY] {
        input.env.picked = Arc::new(BTreeMap::from([(sel.clone(), z)]));
        assert!(fluut_cam::calculate(&input).is_err(), "{z}");
    }
    input.env.picked = Arc::new(BTreeMap::from([(sel, 12.0)]));
    assert!(fluut_cam::calculate(&input).is_ok());
}
