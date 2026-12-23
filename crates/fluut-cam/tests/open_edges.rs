// SPDX-License-Identifier: MIT OR Apache-2.0

//! Flats whose edges do not close in the model (#161): the types that clear a
//! flat do not cut off what may stand on it, and say where the gap is.

mod support;

use fluut_cam::Generated;
use fluut_cam::geometry::face_id;
use support::cam::{Stock, codes, cuts, named, run, tp, try_run_with};
use support::prisms::{Prism, Prisms, embossed};

/// The machining tolerance, the most a tool may go into the part.
const TOL: f64 = 0.01;

fn stock() -> Stock {
    Stock::new([0.0, 0.0, 0.0], [60.0, 45.0, 20.0])
}

/// The ring of the boss or dent of the tests below.
const RING: [[f64; 2]; 4] = [[22.0, 15.0], [38.0, 15.0], [38.0, 29.0], [22.0, 29.0]];

/// How far a flat tool of radius `r` along the cuts of `res` below `top` goes
/// into the boss on [`RING`].
fn in_boss(res: &Generated, r: f64, top: f64) -> f64 {
    let boss = Prisms(vec![Prism::new(&RING, top)]);
    boss.deepest(res, r, 0.0).0
}

fn on_top(kind: &str, passes: &str) -> fluut_model::project::Toolpath {
    tp(
        kind,
        "f6",
        &format!(
            "[geometry]\ndrive_faces = [{{ face = \"{}\" }}]\n\
             [heights]\nbottom = {{ ref = \"selection\" }}\n[passes]\n{passes}",
            face_id("b-0", 5)
        ),
    )
}

const TWO_D: [(&str, &str); 3] = [
    ("pocket_2d", "stepover = 2.5\nstep_down = 20\n"),
    ("optimised_load_2d", "optimal_load = 1.5\nstep_down = 20\n"),
    ("horizontal", "stepover = 3\n"),
];

#[test]
fn an_island_whose_edges_do_not_close_is_not_cut_off() {
    for (kind, passes) in TWO_D {
        // Whole: the tool goes round the boss.
        let whole = embossed(&RING, 6.0, 0.0);
        let r = run(&whole, &on_top(kind, passes), stock());
        assert!(!cuts(&r).is_empty(), "{kind}");
        assert!(in_boss(&r, 3.0, 10.0) <= TOL, "{kind}");
        // With a gap in the edges at its foot nothing is known of the flat.
        for gap in [0.05, 1.0] {
            let g = embossed(&RING, 6.0, gap);
            match try_run_with(&g, &on_top(kind, passes), stock(), None) {
                Ok(r) => {
                    let deep = in_boss(&r, 3.0, 10.0);
                    assert!(deep <= TOL, "{kind} {gap}: {deep} in the boss");
                    assert!(cuts(&r).is_empty(), "{kind} {gap}");
                    assert!(
                        codes(&r).contains(&format!("cam.{kind}.flat_open")),
                        "{kind} {gap}: {:?}",
                        r.diagnostics
                    );
                    assert!(named(&r, RING[0], 1.1), "{:?}", r.diagnostics);
                }
                Err(e) => assert_eq!(e, ["cam.geometry.face_open"], "{kind} {gap}"),
            }
        }
    }
}

#[test]
fn a_dent_whose_edges_do_not_close_is_not_cut_into() {
    // A hole that goes unseen would only cost time, but nothing tells it
    // from a boss.
    let g = embossed(&RING, -2.0, 0.05);
    for (kind, passes) in TWO_D {
        match try_run_with(&g, &on_top(kind, passes), stock(), None) {
            Ok(r) => assert!(
                codes(&r).contains(&format!("cam.{kind}.flat_open")),
                "{kind}: {:?}",
                r.diagnostics
            ),
            Err(e) => assert_eq!(e, ["cam.geometry.face_open"], "{kind}"),
        }
    }
}

#[test]
fn edges_that_nearly_meet_still_close() {
    // Less than a quarter of the tolerance apart.
    let g = embossed(&RING, 6.0, 0.002);
    for (kind, passes) in TWO_D {
        let r = run(&g, &on_top(kind, passes), stock());
        assert!(!cuts(&r).is_empty(), "{kind}");
        assert!(in_boss(&r, 3.0, 10.0) <= TOL, "{kind}");
    }
}

#[test]
fn a_face_toolpath_does_not_take_an_open_flat() {
    let g = embossed(&RING, -2.0, 0.05);
    let t = on_top("face", "stepover = 2\nstep_down = 20\n");
    let e = try_run_with(&g, &t, stock(), None).unwrap_err();
    assert_eq!(e, ["cam.geometry.face_open"]);
    let whole = embossed(&RING, -2.0, 0.0);
    assert!(!cuts(&run(&whole, &t, stock())).is_empty());
}
