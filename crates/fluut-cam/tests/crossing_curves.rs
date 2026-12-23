// SPDX-License-Identifier: MIT OR Apache-2.0

//! Closed curves of a drawing that cross each other (#159): it is not clear
//! what is inside, so the types that clear a shape refuse them.

mod support;

use fluut_cam::geometry::SetupGeometry;
use support::cam::*;

const CURVES: &str = "drive_curves = [{ body = \"b-w\" }]\n";
const CROSS: &str = "cam.geometry.chains_cross";

fn stock() -> Stock {
    Stock::new([0.0; 3], [60.0, 40.0, 20.0])
}

/// Two squares of 16 mm at the stock top; the second starts at `(x, y)`.
fn squares(x: f64, y: f64) -> SetupGeometry {
    let one = |x: f64, y: f64| {
        wire(&[
            [x, y, 20.0],
            [x + 16.0, y, 20.0],
            [x + 16.0, y + 16.0, 20.0],
            [x, y + 16.0, 20.0],
            [x, y, 20.0],
        ])
    };
    let (mut g, mut b) = (one(5.0, 5.0), one(x, y));
    b.bodies[0].id = "b-2".into();
    g.bodies.append(&mut b.bodies);
    g
}

const BOTH: &str = "drive_curves = [{ body = \"b-w\" }, { body = \"b-2\" }]\n";

const TYPES: [(&str, &str, &str); 3] = [
    (
        "pocket_2d",
        "f3",
        "[heights]\nbottom = { ref = \"stock_top\", offset = -2 }\n",
    ),
    (
        "optimised_load_2d",
        "f3",
        "[heights]\nbottom = { ref = \"stock_top\", offset = -2 }\n",
    ),
    ("engrave", "v90", ""),
];

#[test]
fn curves_that_cross_are_an_error_with_the_place() {
    for (kind, tool, own) in TYPES {
        let t = tp(kind, tool, &format!("[geometry]\n{BOTH}{own}"));
        assert_eq!(
            run_err(&squares(13.0, 13.0), &t, stock()),
            [CROSS],
            "{kind}"
        );
        for (x, y) in [(30.0, 5.0), (21.0, 5.0)] {
            // Apart, and with a side in common.
            let r = run(&squares(x, y), &t, stock());
            assert!(cuts(&r).len() > 4, "{kind} at {x}, {y}");
        }
    }
}

#[test]
fn a_boundary_that_crosses_itself_is_an_error() {
    let g = squares(13.0, 13.0);
    let boundary = BOTH.replace("drive_curves", "curves").replace('\n', "");
    for (kind, tool, own) in &TYPES[..2] {
        let t = tp(
            kind,
            tool,
            &format!("[geometry]\n{CURVES}boundary = {{ {boundary} }}\n{own}"),
        );
        assert_eq!(run_err(&g, &t, stock()), [CROSS], "{kind}");
    }
}
