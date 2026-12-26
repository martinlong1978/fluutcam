// SPDX-License-Identifier: MIT OR Apache-2.0

//! Curves of a drawing that the importer cannot read (#192). A toolpath that
//! picks the whole drawing must stop: before, it cut an island away as if it
//! were not in the drawing.

use fluut_core::{Session, Targets};
use fluut_model::Diagnostic;
use std::path::PathBuf;

const LOST: &str = "cam.geometry.curves_incomplete";
const IMPORT: &str = "model.geometry.curves_skipped";

/// An outline of 60 × 40 mm on layer `Part`, and `more`.
fn dxf(more: &str) -> String {
    let outline = "0\nLWPOLYLINE\n8\nPart\n90\n4\n70\n1\n10\n0\n20\n0\n10\n60\n20\n0\n10\n60\n\
                   20\n40\n10\n0\n20\n40\n";
    format!("0\nSECTION\n2\nENTITIES\n{outline}{more}0\nENDSEC\n0\nEOF\n")
}

fn svg(more: &str) -> String {
    format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"60mm\" height=\"40mm\" \
         viewBox=\"0 0 60 40\">\n<rect x=\"0\" y=\"0\" width=\"60\" height=\"40\"/>\n{more}\n</svg>"
    )
}

/// A project with the drawing `text` and one toolpath, `kind` with `geometry`.
fn session(name: &str, text: &str, kind: &str, geometry: &str) -> Session {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("lost-curves")
        .join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    let ext = if text.starts_with('<') { "svg" } else { "dxf" };
    std::fs::write(dir.join(format!("c.{ext}")), text).unwrap();
    std::fs::write(
        dir.join("tools/shop.toml"),
        "format = \"fluut.tools/1\"\nid = \"shop\"\n[[tool]]\nid = \"flat-3\"\n\
         name = \"3 mm flat\"\nnumber = 1\nshape = \"flat\"\ndiameter = 3\n\
         flute_length = 12\n[[tool.preset]]\nmaterial = \"MDF\"\nrpm = 18000\n\
         feed = 1000\nplunge = 300\nstepover = 1.2\nstep_down = 2\n",
    )
    .unwrap();
    let project = format!(
        "format = \"fluut.project/1\"\nname = \"Lost\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\
         [[geometry]]\nid = \"g1\"\npath = \"c.{ext}\"\nkind = \"{ext}\"\nunit = \"mm\"\n\
         [[setup]]\nid = \"s1\"\nname = \"Top\"\nkind = \"three_axis\"\nmaterial = \"MDF\"\n\
         stock = {{ kind = \"block\", margin = [10, 10, 10] }}\n\
         zero = {{ method = \"stock_top_corner\", corner = \"front_left\" }}\n\
         [[setup.toolpath]]\nid = \"t1\"\nname = \"Cut\"\ntype = \"{kind}\"\n\
         tool = \"shop#flat-3\"\n[setup.toolpath.geometry]\n{geometry}\n\
         [setup.toolpath.heights]\nbottom = {{ ref = \"stock_top\", offset = -2 }}\n"
    );
    std::fs::write(dir.join("p.fluut"), project).unwrap();
    Session::open(&dir.join("p.fluut"), &[]).unwrap()
}

fn errors(s: &mut Session) -> Vec<Diagnostic> {
    let r = s.calculate(&Targets::All);
    let errors = r[0].diagnostics.iter().filter(|d| d.is_error());
    errors.cloned().collect()
}

const WHOLE: &str = "drive_curves = [{ body = \"b-g1.1\" }]";

/// An island whose spline has too few knots.
const SPLINE: &str = "0\nSPLINE\n8\nPart\n70\n8\n71\n3\n40\n0\n40\n1\n\
                      10\n20\n20\n15\n10\n40\n20\n15\n10\n40\n20\n25\n10\n20\n20\n25\n";

#[test]
fn a_toolpath_on_a_drawing_that_lost_a_curve_stops() {
    let face = "0\n3DFACE\n8\nPart\n10\n20\n20\n15\n11\n40\n21\n15\n12\n40\n22\n25\n";
    let insert = "0\nINSERT\n8\nPart\n2\nISLAND\n10\n20\n20\n15\n";
    let circle = "0\nCIRCLE\n8\nPart\n10\n30\n20\n20\n40\nfive\n";
    let mut missed = Vec::new();
    // What is lost, and what the message says of its place.
    for (name, text, at) in [
        ("spline", dxf(SPLINE), "layer `Part`"),
        ("circle", dxf(circle), "layer `Part`"),
        ("unknown", dxf(face), "layer `Part`"),
        ("block", dxf(insert), "a layer that is not known"),
        (
            "svg-path",
            svg("<path d=\"M 20 15 L 40 15 L 40 25 oops\"/>"),
            "line 3",
        ),
        (
            "svg-circle",
            svg("<circle cx=\"30\" cy=\"20\" r=\"wide\"/>"),
            "line 3",
        ),
        (
            "svg-moved",
            svg("<circle cx=\"9\" cy=\"9\" r=\"5\" transform=\"shift(20)\"/>"),
            "line 3",
        ),
        ("svg-use", svg("<use href=\"#island\"/>"), "line 3"),
    ] {
        for kind in ["pocket_2d", "contour_2d", "trace"] {
            let mut s = session(&format!("{name}-{kind}"), &text, kind, WHOLE);
            let e = errors(&mut s);
            let told = s.warnings.iter().any(|d| d.code == IMPORT);
            let good = e.len() == 1 && e[0].code == LOST && e[0].message.contains(at);
            if !good || !told {
                missed.push(format!("{name}, {kind}: {e:?}, {:?}", s.warnings));
            }
        }
    }
    assert!(missed.is_empty(), "{}", missed.join("\n"));
}

/// Picks of single curves go on, with a warning: what is missing cannot be
/// seen in the window (#206).
#[test]
fn single_curves_of_such_a_drawing_give_a_warning() {
    const UNREAD: &str = "cam.geometry.drawing_incomplete";
    let single = "drive_curves = [{ edge = \"e-g1.1.0\" }, { edge = \"e-g1.1.1\" }, \
                  { edge = \"e-g1.1.2\" }, { edge = \"e-g1.1.3\" }]";
    let limit = "drive_curves = [{ body = \"b-g1.1\" }]\nboundary = { curves = [{ edge = \"e-g1.1.0\" }, \
                 { edge = \"e-g1.1.1\" }, { edge = \"e-g1.1.2\" }, { edge = \"e-g1.1.3\" }] }";
    // The island alone on its layer: that layer is not there.
    let other = SPLINE.replace("Part", "Other");
    for (name, text, geometry, layer) in [
        ("one-lost", dxf(SPLINE), single, Some("`Part`")),
        ("one-layer", dxf(&other), single, Some("`Other`")),
        ("one-limit", dxf(&other), limit, Some("`Other`")),
        ("one-whole", dxf(&other), WHOLE, None),
        ("one-clean", dxf(""), single, None),
    ] {
        let mut s = session(name, &text, "pocket_2d", geometry);
        let r = s.calculate(&Targets::All);
        let own: Vec<_> = r[0]
            .diagnostics
            .iter()
            .filter(|d| d.code == UNREAD)
            .collect();
        assert_eq!(
            own.len(),
            usize::from(layer.is_some()),
            "{name}: {:?}",
            r[0]
        );
        if let Some(l) = layer {
            assert!(own[0].message.contains(l), "{name}: {}", own[0].message);
            assert!(!own[0].is_error());
            assert!(fluut_core::session::is_machine_risk(UNREAD));
        }
        // The window asks for it in this way.
        let again = s.whole_program_warnings();
        let again = again.iter().filter(|d| d.code == UNREAD).count();
        assert_eq!(again, own.len(), "{name}");
        assert!(Session::is_whole_program_code(UNREAD));
    }
}

/// A place in the frame of the Setup, where the file gives one.
#[test]
fn the_error_says_where_the_curve_is() {
    let text = dxf("0\nCIRCLE\n8\nPart\n10\n30\n20\n20\n40\nfive\n");
    let e = errors(&mut session("where", &text, "pocket_2d", WHOLE));
    // The corner of the stock is 10 mm outside the outline.
    assert!(e[0].message.contains(" at (40.000, 30.000, "), "{e:?}");
}

#[test]
fn a_boundary_that_lost_a_curve_stops_too() {
    let geometry = "drive_curves = [{ edge = \"e-g1.1.0\" }, { edge = \"e-g1.1.1\" }, { edge = \"e-g1.1.2\" }, \
                    { edge = \"e-g1.1.3\" }]\nboundary = { curves = [{ body = \"b-g1.1\" }] }";
    // The same curves without the boundary are no fault.
    let single = geometry.split_once('\n').unwrap().0;
    let e = errors(&mut session("single", &dxf(SPLINE), "pocket_2d", single));
    assert!(e.is_empty(), "{e:?}");
    let e = errors(&mut session(
        "boundary",
        &dxf(SPLINE),
        "pocket_2d",
        geometry,
    ));
    assert!(e.iter().any(|d| d.code == LOST), "{e:?}");
}

/// What is left out on purpose, a line of no length, a curve on another
/// layer, and picks of single curves.
#[test]
fn a_whole_drawing_is_calculated() {
    let text = "0\nTEXT\n8\nPart\n10\n5\n20\n5\n40\n3\n1\nHello\n";
    let point = "0\nLINE\n8\nPart\n10\n5\n20\n5\n11\n5\n21\n5\n";
    let other = SPLINE.replace("Part", "Other");
    for (name, text) in [
        ("text", dxf(text)),
        ("point", dxf(point)),
        ("layer", dxf(&other)),
        ("svg-text", svg("<text x=\"5\" y=\"5\">Hello</text>")),
        ("svg-empty", svg("<path d=\"\"/><circle r=\"0\"/>")),
    ] {
        let mut s = session(name, &text, "pocket_2d", WHOLE);
        // A layer with nothing else on it is not there to be picked.
        let told = |d: &Diagnostic| d.code == IMPORT && d.message.contains("layer `Other`");
        assert_eq!(s.warnings.iter().any(told), name == "layer", "{name}");
        let e = errors(&mut s);
        assert!(e.is_empty(), "{name}: {e:?}");
    }
}
