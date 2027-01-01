// SPDX-License-Identifier: MIT OR Apache-2.0

//! A 2-D toolpath that cuts into the model says so, with the depth and the
//! place, and one that does not is quiet (#171).

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::{SetupGeometry, face_id};
use fluut_cam::{StrategyInput, calculate};
use fluut_geom::Affine;
use fluut_model::project::{SetupKind, Toolpath};
use fluut_model::tools::Tool;
use support::cam::{Stock, codes, load, named, run, run_err, tool, tp};
use support::step::{Profile, Writer};

const CUT: &str = "cam.model.cut_into";
const HANGS: &str = "cam.model.overhang";

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

fn picks(faces: impl IntoIterator<Item = u32>) -> String {
    let list: Vec<String> = (faces.into_iter())
        .map(|f| format!("{{ face = \"{}\" }}", face_id("b-1", f)))
        .collect();
    format!("[geometry]\ndrive_faces = [{}]\n", list.join(", "))
}

fn part(w: Writer) -> SetupGeometry {
    let mut g = load(&w.finish("part"));
    g.bodies[0].id = "b-1".into();
    g
}

/// The depth that the warning names.
fn depth(r: &Generated) -> f64 {
    let d = r.diagnostics.iter().find(|d| d.code == CUT).unwrap();
    let rest = d.message.split("goes ").nth(1).unwrap();
    rest.split(' ').next().unwrap().parse().unwrap()
}

/// A plate 5 mm high with a boss 12 mm high from X 10 to 28 (walls 4 to 7),
/// and one 20 mm high that starts at X `next` (walls 8 to 11).
fn two_bosses(next: f64) -> SetupGeometry {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let a = Profile::rect(10.0, 10.0, 28.0, 30.0);
    let b = Profile::rect(next, 10.0, 50.0, 30.0);
    w.walls(&outer, 0.0, 5.0, true);
    w.walls(&a, 5.0, 12.0, true);
    w.walls(&b, 5.0, 20.0, true);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, &[a.clone(), b.clone()], 5.0, true);
    w.cap(&a, &[], 12.0, true);
    w.cap(&b, &[], 20.0, true);
    part(w)
}

#[test]
fn a_contour_beside_another_boss_names_the_depth_and_the_place() {
    // A flat tool of 6 mm in a gap of 4 mm.
    let t = tp("contour_2d", "f6", &picks(4..8));
    let r = run(&two_bosses(32.0), &t, stock());
    assert!((depth(&r) - 2.0).abs() < 0.05, "{:?}", r.diagnostics);
    assert!(named(&r, [31.0, 20.0], 13.0), "{:?}", r.diagnostics);
    // With stock to leave the tool is further in.
    let own = "[passes]\nstock_to_leave = 0.5\n";
    let t = tp("contour_2d", "f6", &format!("{}{own}", picks(4..8)));
    let r = run(&two_bosses(32.0), &t, stock());
    assert!((depth(&r) - 2.5).abs() < 0.05, "{:?}", r.diagnostics);
    // A gap that is wide enough.
    let t = tp("contour_2d", "f6", &picks(4..8));
    let r = run(&two_bosses(36.0), &t, stock());
    assert!(!codes(&r).contains(&CUT.into()), "{:?}", r.diagnostics);
}

#[test]
fn stock_to_leave_below_nothing_is_no_cut_into_the_model() {
    let own = "[passes]\nstock_to_leave = -0.3\nstock_to_leave_axial = 0\n";
    let t = tp("contour_2d", "f6", &format!("{}{own}", picks(4..8)));
    let r = run(&two_bosses(40.0), &t, stock());
    assert!(!codes(&r).contains(&CUT.into()), "{:?}", r.diagnostics);
}

#[test]
fn a_path_for_the_control_is_held_with_the_tool_beside_it() {
    let own = "[passes]\ncompensation = \"control\"\n[linking]\n\
               lead_in = { kind = \"arc\", radius = 4, length = 4 }\n\
               lead_out = { kind = \"arc\", radius = 4, length = 4 }\n";
    for (next, cut) in [(32.0, true), (45.0, false)] {
        let t = tp("contour_2d", "f6", &format!("{}{own}", picks(4..8)));
        let r = run(&two_bosses(next), &t, stock());
        assert_eq!(codes(&r).contains(&CUT.into()), cut, "{:?}", r.diagnostics);
    }
}

#[test]
fn a_chamfer_is_no_cut_into_the_model_but_its_flank_is() {
    let own = "[passes]\nchamfer_width = 1\n";
    for (next, cut) in [(31.0, true), (45.0, false)] {
        // With a side that is set it is told.
        let side = "side = \"outside\"\n";
        let t = tp("chamfer_2d", "v90", &format!("{}{own}{side}", picks(4..8)));
        let r = run(&two_bosses(next), &t, stock());
        let part_cut = "cam.chamfer_2d.part_cut";
        for code in [CUT, part_cut] {
            assert_eq!(codes(&r).contains(&code.into()), cut, "{:?}", r.diagnostics);
        }
        // Without one the toolpath stops.
        let t = tp("chamfer_2d", "v90", &format!("{}{own}", picks(4..8)));
        if cut {
            assert_eq!(run_err(&two_bosses(next), &t, stock()), [part_cut]);
        } else {
            let auto = run(&two_bosses(next), &t, stock());
            assert!(auto.result.segments().eq(r.result.segments()));
        }
    }
}

/// A slot 20 mm wide at the bottom, 10 mm wide from Z 14 up: its floor is
/// face 14.
fn t_slot() -> (SetupGeometry, u32) {
    let mut w = Writer::new([0.0; 3]);
    let outer = Profile::rect(0.0, 0.0, 60.0, 40.0);
    let wide = Profile::rect(10.0, 10.0, 50.0, 30.0);
    let lips = Profile::rect(10.0, 15.0, 50.0, 25.0);
    w.walls(&outer, 0.0, 20.0, true);
    w.walls(&wide, 8.0, 14.0, false);
    w.walls(&lips, 14.0, 20.0, false);
    w.cap(&outer, &[], 0.0, false);
    w.cap(&outer, std::slice::from_ref(&lips), 20.0, true);
    w.cap(&wide, &[], 8.0, true);
    w.cap(&wide, std::slice::from_ref(&lips), 14.0, false);
    (part(w), 14)
}

fn with_tool(g: &SetupGeometry, t: &Toolpath, tool: &Tool) -> Generated {
    calculate(&StrategyInput {
        toolpath: t,
        geometry: g,
        tool,
        material: Some("MDF"),
        setup_kind: SetupKind::ThreeAxis,
        env: stock().env(),
        stock: Some(stock().aabb()),
        to_work: Affine::identity(),
        machine: None,
        post: None,
        in_process: None,
        flat_of: None,
        inlay: None,
        rotary: None,
        monitor: None,
    })
    .unwrap()
}

#[test]
fn lips_over_the_floor_count_unless_the_shank_is_narrow() {
    let (g, floor) = t_slot();
    // With open edges the tool keeps off what hangs over the floor (#238).
    let r = run(&g, &tp("pocket_2d", "f6", &picks([floor])), stock());
    assert!(!codes(&r).contains(&CUT.into()), "{:?}", r.diagnostics);
    let floor = format!("{}open_edges = false\n", picks([floor]));
    let r = run(&g, &tp("pocket_2d", "f6", &floor), stock());
    assert!(codes(&r).contains(&CUT.into()), "{:?}", r.diagnostics);
    // A cutter that goes under the lips beside its shank cannot be checked
    // there, and that is said instead.
    let slotter = Tool {
        diameter: 6.0,
        flute_length: Some(5.0),
        shank_diameter: Some(1.0),
        ..tool("f6")
    };
    let own = "[heights]\ntop = { ref = \"selection\", offset = 5 }\n\
               feed = { ref = \"stock_top\", offset = 2 }\n";
    let t = tp("pocket_2d", "f6", &format!("{floor}{own}"));
    let r = with_tool(&g, &t, &slotter);
    assert!(codes(&r).contains(&HANGS.into()), "{:?}", r.diagnostics);
}

#[test]
fn letters_in_a_face_are_no_cut_into_the_model() {
    // The outline of the high boss as a line to follow 1 mm deep: only what
    // is above the line counts.
    let g = two_bosses(36.0);
    let id = |f: u32| format!("{{ face = \"{}\" }}", face_id("b-1", f));
    let t = tp(
        "trace",
        "f6",
        &format!(
            "[geometry]\ndrive_curves = [{}]\n[heights]\n\
             top = {{ ref = \"selection\" }}\nbottom = {{ ref = \"selection\", offset = -1 }}\n",
            id(15)
        ),
    );
    let r = run(&g, &t, stock());
    assert!(!codes(&r).contains(&CUT.into()), "{:?}", r.diagnostics);
}
