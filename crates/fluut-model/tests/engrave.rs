// SPDX-License-Identifier: MIT OR Apache-2.0

//! The settings of V-carving (#146, D19 §4.5): the file, the edits and the
//! rules.

use fluut_model::Diagnostic;
use fluut_model::edit::{Edit, apply};
use fluut_model::hash::toolpath_r_text;
use fluut_model::params::Sel;
use fluut_model::project::{Project, SetupKind, read, write};
use fluut_model::resolve::{Engrave, Lines, resolve};
use fluut_model::sheet;
use fluut_model::tools::{Tool, ToolLibrary};
use fluut_model::validate::{ValidateCx, validate};

fn text(geometry: &str, passes: &str) -> String {
    format!(
        "format = \"fluut.project/1.5\"\nname = \"P\"\nunits = \"mm\"\n\
         machine = \"fluut/generic-3axis-router@1\"\n\n[[setup]]\nid = \"s1\"\nname = \"Top\"\n\
         \n  [[setup.toolpath]]\n  id = \"t1\"\n  name = \"Sign\"\n  type = \"engrave\"\n  \
         tool = \"shop#v\"\n\n    [setup.toolpath.geometry]\n    \
         drive_curves = [{{ edge = \"e-1.1\" }}]\n{geometry}\
         \n    [setup.toolpath.passes]\n{passes}"
    )
}

fn project(geometry: &str, passes: &str) -> Project {
    let l = read(&text(geometry, passes)).unwrap();
    assert!(l.warnings.is_empty(), "{:?}", l.warnings);
    l.project
}

/// A V tool of 12 mm with this full angle, and more of its fields.
fn v(angle: f64, more: &str) -> Tool {
    let src = format!(
        "format = \"fluut.tools/1\"\nid = \"shop\"\n[[tool]]\nid = \"v\"\nshape = \"v\"\n\
         diameter = 12\nhalf_angle_deg = {}\n{more}\n[[tool.preset]]\nmaterial = \"MDF\"\n\
         rpm = 18000\nfeed = 2000\nplunge = 500\nstepover = 1\nstep_down = 1\n",
        0.5 * angle
    );
    ToolLibrary::parse(&src).unwrap().0.tools.remove(0)
}

fn found(p: &Project, cx: &ValidateCx) -> Vec<Diagnostic> {
    validate(p.toolpath("t1").unwrap().1, cx)
}

fn codes(geometry: &str, passes: &str, tool: &Tool) -> Vec<String> {
    let cx = ValidateCx {
        material: Some("MDF"),
        ..ValidateCx::new(Some(tool))
    };
    let d = found(&project(geometry, passes), &cx);
    d.into_iter().map(|d| d.code).collect()
}

fn engrave(passes: &str, tool: &Tool) -> Engrave {
    let p = project("", passes);
    let r = resolve(&p.toolpath("t1").unwrap().1.params, tool, Some("MDF"));
    r.engrave().unwrap().clone()
}

const NONE: [&str; 0] = [];

#[test]
fn the_settings_are_read_and_written_without_a_change() {
    let p = project(
        "    border       = { curves = [{ edge = \"e-1.2\" }] }\n    rest_from    = \"previous\"\n",
        "    max_depth         = 4\n    step_down         = 1.5\n    stepover          = 0.3\n    \
         corner_sharpening = false\n    \
         flat_tools        = [{ tool = \"shop#a\" }, { tool = \"shop#b\", stepover = 1.2 }]\n    \
         clear_flat        = true\n    lines             = \"open\"\n    line_width        = 0.8\n",
    );
    let t = p.toolpath("t1").unwrap().1;
    assert_eq!(t.tool_list().unwrap().len(), 2);
    assert_eq!(t.tool_ref(), "shop#v");
    let out = write(&p);
    let again = read(&out).unwrap();
    assert!(again.warnings.is_empty(), "{:?}", again.warnings);
    assert_eq!(again.project, p);
    assert_eq!(write(&again.project), out);
    // The border is a selection like the others: its picks are proven, moved
    // and named with them.
    let picks = t.params.selections();
    let border = (
        "geometry.border.curves".to_owned(),
        Sel::Edge("e-1.2".into()),
    );
    assert!(picks.contains(&border), "{picks:?}");
    for (key, v) in [
        ("geometry.border.distance", "12.5"),
        ("passes.line_depth", "0.4"),
        ("passes.lines", "\"all\""),
        ("passes.clear_flat", "false"),
        ("passes.flat_tools", "[{ tool = \"shop#c\" }]"),
    ] {
        let e = Edit::set_toolpath_field("t1", key, Some(v));
        let q = apply(&p, &e).unwrap().0;
        assert_ne!(q, p, "{key}");
        assert_eq!(read(&write(&q)).unwrap().project, q, "{key}");
    }
}

#[test]
fn what_is_not_given_has_a_careful_value() {
    let e = engrave("", &v(60.0, "tip_diameter = 0.4"));
    // Corners are sharp, flat areas are cleared, and only open curves are
    // lines.
    assert!(e.corner_sharpening && e.clear_flat);
    assert_eq!((e.lines, e.line_depth), (Lines::Open, None));
    // Ridges of at most 0.1 mm, whatever the stepover of the preset is.
    let tan = libm::tan(30f64.to_radians());
    assert!(
        (e.stepover - (1.7 * 0.2 + 0.2 * tan)).abs() < 1e-12,
        "{}",
        e.stepover
    );
    assert!(e.ridge(30f64.to_radians(), 0.2) < 0.1);
    let pointed = engrave("", &v(60.0, ""));
    assert!((pointed.ridge(30f64.to_radians(), 0.0) - 0.1).abs() < 1e-12);
    let pointed = engrave("    stepover = 1\n", &v(60.0, ""));
    let high = pointed.ridge(30f64.to_radians(), 0.0);
    assert!((high - 0.5 / tan).abs() < 1e-12, "{high}");
    // A tip wider than the stepover leaves none.
    assert_eq!(pointed.ridge(30f64.to_radians(), 0.6), 0.0);
}

#[test]
fn the_width_of_a_line_gives_its_depth() {
    let tool = v(60.0, "tip_diameter = 0.4");
    let d = engrave("    line_width = 2\n", &tool).line_depth.unwrap();
    assert!(
        (d - 0.8 / libm::tan(30f64.to_radians())).abs() < 1e-12,
        "{d}"
    );
    assert_eq!(
        engrave("    line_depth = 0.7\n", &tool).line_depth,
        Some(0.7)
    );
}

#[test]
fn the_rules_of_lines() {
    let tool = v(60.0, "tip_diameter = 0.4\nflute_length = 6");
    let of = |passes: &str| codes("", passes, &tool);
    assert_eq!(of("    line_depth = 1\n"), NONE);
    assert_eq!(of("    line_width = 1\n"), NONE);
    assert_eq!(
        of("    line_depth = 1\n    line_width = 1\n"),
        ["param.engrave.line.both"]
    );
    assert_eq!(
        of("    line_depth = 0\n"),
        ["param.engrave.line_depth.range"]
    );
    // No wider than the flat of the tip: it would not cut at all.
    assert_eq!(
        of("    line_width = 0.4\n"),
        ["param.engrave.line_width.tip"]
    );
    assert_eq!(
        of("    line_depth = 7\n"),
        ["param.engrave.line_depth.flute"]
    );
    // The cone is 10.05 high.
    assert_eq!(
        of("    line_depth = 10.1\n"),
        [
            "param.engrave.line_depth.cone",
            "param.engrave.line_depth.flute"
        ]
    );
    assert_eq!(
        of("    line_width = 12.1\n"),
        [
            "param.engrave.line_width.cone",
            "param.engrave.line_width.flute"
        ]
    );
    assert_eq!(
        of("    lines = \"all\"\n"),
        ["param.engrave.line_depth.missing"]
    );
    assert_eq!(of("    lines = \"all\"\n    line_depth = 1\n"), NONE);
    let unused = codes(
        "    border = { distance = 5 }\n",
        "    lines = \"all\"\n    line_depth = 1\n",
        &tool,
    );
    assert_eq!(unused, ["param.engrave.lines.unused"]);
}

#[test]
fn the_rules_of_the_border() {
    let tool = v(90.0, "");
    let of = |b: &str| codes(&format!("    border = {b}\n"), "", &tool);
    assert_eq!(of("{ distance = 5 }"), NONE);
    assert_eq!(of("{ curves = [{ edge = \"e-1.2\" }] }"), NONE);
    assert_eq!(
        of("{ curves = [{ edge = \"e-1.2\" }], distance = 5 }"),
        ["param.engrave.border.both"]
    );
    assert_eq!(of("{ curves = [] }"), ["param.engrave.border.empty"]);
    assert_eq!(
        of("{ distance = 0 }"),
        ["param.engrave.border.distance.range"]
    );
}

#[test]
fn the_rules_of_the_flat_areas() {
    let tool = v(90.0, "");
    let of = |passes: &str| codes("", passes, &tool);
    let list = "    flat_tools = [{ tool = \"shop#a\" }]\n";
    assert_eq!(of(list), NONE);
    assert_eq!(of("    clear_flat = false\n"), NONE);
    // The V tool leaves what is too narrow for the others.
    assert_eq!(of(&format!("{list}    clear_flat = false\n")), NONE);
    assert_eq!(of("    stepover = 0\n"), ["param.engrave.stepover.range"]);
    // Passes so far apart leave strips between them that nothing cuts.
    let wide = "    stepover = 5\n    max_depth = 2\n";
    assert_eq!(of(wide), ["param.engrave.stepover.max"]);
    assert_eq!(of(&format!("{wide}    clear_flat = false\n")), NONE);
    // An empty list is no list: the V tool clears.
    assert_eq!(of("    flat_tools = []\n"), NONE);
    let p = project("", "    flat_tools = []\n");
    assert!(p.toolpath("t1").unwrap().1.tool_list().is_none());
    // The step down and the stepover of the V tool stay beside the list, and
    // everything else is still looked at.
    let beside = format!("{list}    step_down = 1\n    stepover = 0.5\n    max_depth = 6.5\n");
    assert_eq!(of(&beside), ["param.engrave.max_depth.cone"]);
}

/// The strategies take the tool as a cone with a flat tip. A rounded tip cuts
/// wider than that at every depth, so it is refused, and the message names
/// the flat tip with the same walls.
#[test]
fn a_rounded_tip_is_refused() {
    let round = v(60.0, "corner_radius = 0.5");
    let cx = ValidateCx {
        material: Some("MDF"),
        ..ValidateCx::new(Some(&round))
    };
    let d = found(&project("", ""), &cx);
    assert_eq!(d.len(), 1, "{d:?}");
    assert_eq!(d[0].code, "param.engrave.tip_shape");
    assert_eq!(d[0].field.as_deref(), Some("tool"));
    // 2 · 0.5 · (1 − sin 30°) / cos 30°.
    assert!(d[0].message.contains("0.577"), "{}", d[0].message);
    // With nothing to go wrong it runs.
    assert_eq!(codes("", "", &v(60.0, "corner_radius = 0")), NONE);
    // The result depends on it: a tool that gets one is out of date.
    let p = project("", "");
    let t = p.toolpath("t1").unwrap().1;
    let hash = |x: &Tool| toolpath_r_text(t, Some(x), None);
    assert_ne!(hash(&round), hash(&v(60.0, "")));
    let q = read(&text("", "").replace("\"engrave\"", "\"chamfer_2d\""));
    let q = q.unwrap().project;
    let d = found(&q, &cx);
    assert!(d.iter().any(|d| d.code == "param.chamfer_2d.tip_shape"));
}

/// The outline of a V tool with a flat end of radius `rt` that a corner of
/// radius `b` joins to the cone: how wide it is at height `z`. The corner is a
/// circle that touches the flat and the side of the cone.
fn width_of(t: &Tool, z: f64) -> f64 {
    let (rt, b) = (t.tip_radius(), t.corner_radius.unwrap());
    let a = t.v_angle().unwrap();
    let mid = [rt, b];
    // The circle ends where its outward direction is square to the side.
    let (sin, cos) = libm::sincos(a);
    let end = [mid[0] + b * cos, mid[1] - b * sin];
    if z >= end[1] {
        return end[0] + (z - end[1]) * sin / cos;
    }
    mid[0] + (b * b - (b - z) * (b - z)).max(0.0).sqrt()
}

/// The flat tip in the message is measured here on the outline of the round
/// one: it is the smallest one whose cone holds the whole tool. With less the
/// walls would be cut too far.
#[test]
fn the_flat_tip_for_a_rounded_one_holds_the_tool() {
    for angle in [20.0, 30.0, 60.0, 90.0, 120.0] {
        for tip in [0.0, 0.2, 1.0] {
            for b in [0.1, 0.5, 1.0] {
                let what = format!("{angle}° tip {tip} corner {b}");
                let more = format!("tip_diameter = {tip:?}\ncorner_radius = {b:?}");
                let t = v(angle, &more);
                let cx = ValidateCx {
                    material: Some("MDF"),
                    ..ValidateCx::new(Some(&t))
                };
                let d = found(&project("", ""), &cx);
                let m = &d.iter().find(|d| d.code.ends_with("tip_shape"));
                let m = &m.unwrap_or_else(|| panic!("{what}: {d:?}")).message;
                let said = m.split("a flat tip of ").nth(1).unwrap();
                let said: f64 = said.split(' ').next().unwrap().parse().unwrap();
                let tan = libm::tan(t.v_angle().unwrap());
                // How wide the end of a cone has to be to hold the tool.
                let flat = (0..=20_000)
                    .map(|i| 3.0 * f64::from(i) / 20_000.0)
                    .map(|z| 2.0 * (width_of(&t, z) - z * tan))
                    .fold(0.0, f64::max);
                assert!((said - flat).abs() < 6e-4, "{what}: {said}, not {flat}");
            }
        }
    }
}

/// Which depth the curves need is known only when they are read, so one of
/// the two is enough here.
#[test]
fn one_of_the_depths_has_to_be_given_on_a_sheet() {
    let tool = v(60.0, "");
    let of = |passes: &str| -> Vec<String> {
        let cx = ValidateCx {
            material: Some("MDF"),
            setup_kind: SetupKind::Sheet,
            ..ValidateCx::new(Some(&tool))
        };
        let d = found(&project("", passes), &cx);
        d.into_iter().map(|d| d.code).collect()
    };
    assert_eq!(of(""), ["param.sheet.depth"]);
    assert_eq!(of("    max_depth = 2\n"), NONE);
    assert_eq!(of("    line_width = 1\n"), NONE);
    // This is the one message about it.
    assert_eq!(of("    lines = \"all\"\n"), ["param.sheet.depth"]);
}

#[test]
fn the_depth_of_a_sheet_is_that_of_the_lines_when_there_are_only_lines() {
    let field = |passes: &str| {
        let p = project("", passes);
        sheet::depth_field(&p.toolpath("t1").unwrap().1.params)
    };
    assert_eq!(field(""), Some("passes.max_depth"));
    assert_eq!(field("    line_width = 1\n"), Some("passes.line_width"));
    assert_eq!(
        field("    line_width = 1\n    max_depth = 2\n"),
        Some("passes.max_depth")
    );
    assert_eq!(field("    lines = \"all\"\n"), Some("passes.line_depth"));
}
