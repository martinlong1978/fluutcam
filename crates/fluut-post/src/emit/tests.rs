// SPDX-License-Identifier: MIT OR Apache-2.0

use super::*;
use crate::job::SetupKind;
use crate::job::{Approach, Feeds, MachineInfo, Provenance, ToolInfo};
use crate::{Post, resolve_post};
use fluut_geom::Point3;
use fluut_model::{DefRef, MemStore};
use fluut_path::{
    CycleKind, CycleParams, FeedRef, MarkerKind, MotionInfo, Pass, PassKind, ToolpathResult,
};
use std::sync::Arc;

/// The canned cycles in the controller's words (#86).
mod cycles;
/// The first move of a tool that may be anywhere (#170, #172).
mod first_moves;
/// The rotary axis: its sense and its clamp (#69).
mod rotary;

mod zeros;

const POST: &str = r#"
id = "t"
version = "1.0"
[arcs]
enabled = false
[words.X]
prefix = "X"
when = "changed"
[words.Y]
prefix = "Y"
when = "changed"
[words.Z]
prefix = "Z"
when = "changed"
[words.F]
decimals = 0
when = "changed"
[blocks.header]
lines = ["%", "G21 G90"]
[blocks.footer]
lines = ["M30", "%"]
[blocks.program_end]
mode = "noop"
[tool_change]
styles = ["one_file_per_tool", "m6_tool_table"]
[blocks.tool_change]
lines = ["T[T] M6", { when = "machine.tool_changer == 'manual'", line = "M0 ([TOOLNAME])" }]
[blocks.spindle_on]
lines = ["M3 S[S]"]
[blocks.spindle_off]
lines = ["M5"]
[blocks.toolpath_start]
lines = ["([TOOLPATH_NAME])"]
[blocks.rapid]
lines = ["G0 [X] [Y] [Z]"]
[blocks.feed]
lines = ["G1 [X] [Y] [Z] F[F]"]
[dialect]
g_codes = ["G0", "G1", "G4", "G10", "G17", "G18", "G19", "G40", "G49", "G54", "G55", "G80", "G90", "G91", "G94"]
m_codes = ["M0", "M1", "M2", "M3", "M4", "M5", "M7", "M8", "M9", "M10", "M11", "M30"]
axes = ["X", "Y", "Z"]
words = ["I", "J", "K", "R", "F", "S", "T", "P", "Q", "L", "N", "H", "D"]
integer_words = ["N", "T"]
percent = true
"#;

fn compiled(extra: &str) -> CompiledPost {
    compiled_stack(&[extra])
}

/// `extras` as a chain of child layers over the base post, each extending
/// the one before, so they may set the same tables.
fn compiled_stack(extras: &[&str]) -> CompiledPost {
    let mut s = MemStore::new();
    s.insert_toml(POST).unwrap();
    let mut parent = "t".to_owned();
    for (i, x) in extras.iter().enumerate() {
        let id = format!("c{i}");
        s.insert_toml(&format!(
            "id='{id}'\nversion='1.0'\nextends='{parent}'\n{x}"
        ))
        .unwrap();
        parent = id;
    }
    let r = resolve_post(&s, &DefRef::parse(&parent).unwrap(), None).unwrap();
    CompiledPost::compile(Post::load(&r).unwrap()).unwrap()
}

/// Line moves from `start` through `moves`, one pass.
fn result(start: [f64; 3], moves: &[(Motion, FeedRef, [f64; 3])]) -> Arc<ToolpathResult> {
    let p = |c: [f64; 3]| AxisPos::xyz(Point3::new(c[0], c[1], c[2]));
    let mut a = p(start);
    let segs = moves
        .iter()
        .map(|&(motion, feed, to)| {
            let b = p(to);
            let s = Segment::Line {
                a,
                b,
                m: MotionInfo::new(motion, feed, 0.01),
            };
            a = b;
            s
        })
        .collect();
    Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap())
}

fn pocket() -> Arc<ToolpathResult> {
    use FeedRef as F;
    use Motion as M;
    result(
        [0.0, 0.0, 10.0],
        &[
            (M::Rapid, F::Rapid, [0.0, 0.0, 5.0]),
            (M::Plunge, F::Plunge, [0.0, 0.0, -1.0]),
            (M::Cut, F::Cut, [10.0, 0.0, -1.0]),
            (M::Cut, F::Cut, [10.0, 5.0, -1.0]),
            (M::Retract, F::Rapid, [10.0, 5.0, 5.0]),
        ],
    )
}

fn toolpath(name: &str, tool: u32, r: Arc<ToolpathResult>) -> ToolpathJob {
    ToolpathJob {
        name: name.into(),
        kind: "pocket_2d".into(),
        tool: ToolInfo {
            number: tool,
            name: format!("flat {tool}"),
            diameter: 6.0,
            corner_radius: 0.0,
        },
        spindle_rpm: 12000.0,
        coolant: Coolant::Off,
        feeds: Feeds {
            cut: 1000.0,
            plunge: 300.0,
            ..Feeds::default()
        },
        tap_pitch: None,
        chip_break_retract: None,
        safe_z: 5.0,
        result: r,
    }
}

fn job(tps: Vec<ToolpathJob>) -> PostJob {
    PostJob {
        provenance: Provenance {
            post_id: "c".into(),
            ..Provenance::default()
        },
        machine: MachineInfo {
            name: "router".into(),
            tool_changer: "atc".into(),
            has_rotary: false,
            tool_change: Style::M6ToolTable,
            ..MachineInfo::default()
        },
        setups: vec![SetupJob {
            name: "Top".into(),
            toolpaths: tps,
            ..SetupJob::default()
        }],
        ..PostJob::default()
    }
}

fn lines(out: &PostOutput) -> Vec<&str> {
    out.files[0].lines().collect()
}

#[test]
fn minimal_program() {
    let out = post(&job(vec![toolpath("Pocket", 1, pocket())]), &compiled("")).unwrap();
    let v = env!("CARGO_PKG_VERSION");
    assert_eq!(
        out.files[0],
        format!(
            "(FluutCAM {v})\n(Post: c)\n%\nG21 G90\nT1 M6\nM3 S12000\n(Pocket)\n\
             G0 Z10\nG0 X0 Y0\nG0 Z5\nG1 Z-1 F300\nG1 X10 F1000\nG1 Y5\nG0 Z5\nM5\nM30\n%\n"
        )
    );
}

#[test]
fn line_with_only_suppressed_words_and_current_motion_code_dropped() {
    use FeedRef as F;
    use Motion as M;
    let r = result(
        [0.0, 0.0, 10.0],
        &[
            (M::Rapid, F::Rapid, [0.0, 0.0, 5.0]),
            (M::Rapid, F::Rapid, [10.0, 0.0, 5.0]),
        ],
    );
    let c = compiled("[blocks.rapid]\nlines = ['G0 [X] [Y]', 'G0 [Z]', 'M7 [Z]']");
    let out = post(&job(vec![toolpath("R", 1, r)]), &c).unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "G0 Z10").unwrap();
    // The first rapids go up to the height of the toolpath's start (Z10) and
    // over it, then Z5 changes only Z, and the move to X10 changes only X.
    assert_eq!(
        &l[i..i + 9],
        [
            "G0 Z10", "M7", "G0 X0 Y0", "M7", "M7", "G0 Z5", "M7", "G0 X10", "M7"
        ]
    );
}

#[test]
fn tool_change_only_on_change_and_axes_rewritten_after() {
    let j = job(vec![
        toolpath("A", 1, pocket()),
        toolpath("B", 1, pocket()),
        toolpath("C", 2, pocket()),
    ]);
    let out = post(&j, &compiled("")).unwrap();
    let l = lines(&out);
    assert_eq!(l.iter().filter(|x| x.ends_with("M6")).count(), 2);
    let t2 = l.iter().position(|x| *x == "T2 M6").unwrap();
    assert_eq!(l[t2 - 1], "M5");
    assert_eq!(l[t2 + 1], "M3 S12000");
    // After the tool change every axis is written again, Z first (#170).
    assert_eq!(l[t2 + 3..t2 + 5], ["G0 Z10", "G0 X0 Y0"]);
    // Toolpath B starts at the same place as A ended, but `([TOOLPATH_NAME])`
    // is a non-motion block, so its first move is written in full too.
    let b = l.iter().position(|x| *x == "(B)").unwrap();
    assert_eq!(l[b + 1], "G0 X0 Y0 Z10");
}

#[test]
fn conditional_line() {
    let mut j = job(vec![toolpath("A", 3, pocket())]);
    j.machine.tool_changer = "manual".into();
    let out = post(&j, &compiled("")).unwrap();
    assert!(lines(&out).contains(&"M0 (flat 3)"));
}

#[test]
fn line_numbers_skip_percent() {
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[line_numbering]\nenabled=true\nstart=10\nincrement=5"),
    )
    .unwrap();
    let l = lines(&out);
    assert_eq!(l[2], "%");
    assert_eq!(l[3], "N10 G21 G90");
    assert_eq!(l[4], "N15 T1 M6");
    assert_eq!(*l.last().unwrap(), "%");
}

#[test]
fn crlf_and_inch() {
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled(
            "[output]\nline_ending='crlf'\nunits='inch'\n\
             [blocks.header]\nlines=['[UNITS] G90']",
        ),
    )
    .unwrap();
    assert!(out.files[0].contains("\r\nG20 G90\r\n"));
    assert!(out.files[0].contains("\r\nG1 X0.394 F39\r\n"));
    assert!(!out.files[0].replace("\r\n", "").contains('\n'));
}

#[test]
fn line_map_covers_motion_lines() {
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &compiled("")).unwrap();
    let l = lines(&out);
    assert_eq!(out.line_map.len(), 5);
    for (k, e) in out.line_map.iter().enumerate() {
        assert!(l[e.line].starts_with('G'), "{}", l[e.line]);
        assert_eq!((e.setup, e.toolpath, e.pass, e.segment), (0, 0, 0, k));
    }
}

#[test]
fn plunge_and_retract_blocks_used_when_defined() {
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[blocks.plunge]\nlines=['G1 [Z] F[F] (plunge)']\n[blocks.retract]\nlines=['G0 [Z] (up)']\n[blocks.first_feed]\nlines=['G1 [X] [Y] [Z] F[F] (first)']"),
    )
    .unwrap();
    let l = lines(&out);
    assert!(l.contains(&"G1 Z-1 F300 (plunge)"));
    assert!(l.contains(&"G1 X10 F1000 (first)"));
    assert!(l.contains(&"G1 Y5"));
    // The final move is a retract at rapid feed, so it is a rapid event.
    assert!(l.contains(&"G0 Z5"));
}

// --- arcs and helices (Task 7) ----------------------------------------------

const ARCS: &str = r#"
[arcs]
enabled = true
[words.I]
prefix = "I"
[words.J]
prefix = "J"
[words.K]
prefix = "K"
[words.R]
prefix = "R"
[blocks.arc_cw]
lines = ["G2 [X] [Y] [Z] [I] [J] [K] [R] F[F]"]
[blocks.arc_ccw]
lines = ["G3 [X] [Y] [Z] [I] [J] [K] [R] F[F]"]
"#;

fn p3(c: [f64; 3]) -> AxisPos {
    AxisPos::xyz(Point3::new(c[0], c[1], c[2]))
}

fn unit(v: [f64; 3]) -> fluut_geom::UnitVec3 {
    fluut_geom::UnitVec3::new(fluut_geom::Vec3::new(v[0], v[1], v[2])).unwrap()
}

/// One arc (or helix) segment as the whole toolpath.
fn arc_result(
    a: [f64; 3],
    b: [f64; 3],
    c: [f64; 3],
    n: [f64; 3],
    sweep: f64,
    helix: bool,
) -> Arc<ToolpathResult> {
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let (a, b, centre, normal) = (p3(a), p3(b), Point3::new(c[0], c[1], c[2]), unit(n));
    let seg = if helix {
        Segment::Helix {
            a,
            b,
            centre,
            normal,
            sweep,
            m,
        }
    } else {
        Segment::Arc {
            a,
            b,
            centre,
            normal,
            sweep,
            m,
        }
    };
    Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, vec![seg])]).unwrap())
}

fn motion_lines(extra: &str, r: Arc<ToolpathResult>) -> Vec<String> {
    let out = post(
        &job(vec![toolpath("A", 1, r)]),
        &compiled_stack(&[ARCS, extra]),
    )
    .unwrap();
    out.line_map
        .iter()
        .map(|e| lines(&out)[e.line].to_owned())
        .collect()
}

const Q: f64 = std::f64::consts::FRAC_PI_2;

#[test]
fn quarter_arcs_in_each_plane() {
    let o = [0.0; 3];
    let cases = [
        // (start, end, normal, sweep, expected)
        (
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 1.0],
            Q,
            "G3 X0 Y10 I-10 J0 F1000",
        ),
        (
            [10.0, 0.0, 0.0],
            [0.0, -10.0, 0.0],
            [0.0, 0.0, -1.0],
            Q,
            "G2 X0 Y-10 I-10 J0 F1000",
        ),
        (
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0, 0.0, -1.0],
            -Q,
            "G3 X0 Y10 I-10 J0 F1000",
        ),
        (
            [10.0, 0.0, 0.0],
            [0.0, 0.0, -10.0],
            [0.0, 1.0, 0.0],
            Q,
            "G3 X0 Z-10 I-10 K0 F1000",
        ),
        (
            [0.0, 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [1.0, 0.0, 0.0],
            Q,
            "G3 Y0 Z10 J-10 K0 F1000",
        ),
        (
            [0.0, 10.0, 0.0],
            [0.0, 0.0, -10.0],
            [-1.0, 0.0, 0.0],
            Q,
            "G2 Y0 Z-10 J-10 K0 F1000",
        ),
    ];
    for (a, b, n, sw, want) in cases {
        assert_eq!(motion_lines("", arc_result(a, b, o, n, sw, false)), [want]);
    }
}

#[test]
fn full_circle_by_max_sweep() {
    let a = [10.0, 0.0, 0.0];
    let r = || arc_result(a, a, [0.0; 3], [0.0, 0.0, 1.0], 4.0 * Q, false);
    assert_eq!(motion_lines("", r()), ["G3 X10 Y0 I-10 J0 F1000"]);
    assert_eq!(
        motion_lines("[arcs]\nmax_sweep_deg = { ijk_incremental = 180 }", r()),
        ["G3 X-10 Y0 I-10 J0 F1000", "G3 X10 Y0 I10 J0"]
    );
}

#[test]
fn r_mode() {
    let cfg = "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 180 }";
    let half = arc_result(
        [10.0, 0.0, 0.0],
        [-10.0, 0.0, 0.0],
        [0.0; 3],
        [0.0, 0.0, 1.0],
        2.0 * Q,
        false,
    );
    assert_eq!(motion_lines(cfg, half), ["G3 X-10 Y0 R10 F1000"]);
    // 270° is split into two 135° arcs.
    let three_q = arc_result(
        [10.0, 0.0, 0.0],
        [0.0, -10.0, 0.0],
        [0.0; 3],
        [0.0, 0.0, 1.0],
        3.0 * Q,
        false,
    );
    let l = motion_lines(cfg, three_q);
    assert_eq!(l.len(), 2);
    assert!(l.iter().all(|x| x.contains(" R10")), "{l:?}");
    assert!(l[1].starts_with("G3 X0 Y-10"), "{l:?}");
}

/// An arc about +Z from angle `from` through `sweep`, radians.
fn turn(c: [f64; 2], r: f64, from: f64, sweep: f64) -> Arc<ToolpathResult> {
    let at = |t: f64| [c[0] + r * libm::cos(t), c[1] + r * libm::sin(t), 0.0];
    arc_result(
        at(from),
        at(from + sweep),
        [c[0], c[1], 0.0],
        [0.0, 0.0, 1.0],
        sweep,
        false,
    )
}

/// The sweep limit belongs to the centre form (#85): Masso takes R only up
/// to 90 degrees, and I and J for any arc.
#[test]
fn each_centre_form_has_its_own_sweep_limit() {
    let half = || turn([0.0; 2], 10.0, 0.0, 2.0 * Q);
    let limits = "max_sweep_deg = { ijk_incremental = 360, r = 90 }";
    assert_eq!(
        motion_lines(&format!("[arcs]\n{limits}"), half()),
        ["G3 X-10 Y0 I-10 J0 F1000"]
    );
    assert_eq!(
        motion_lines(&format!("[arcs]\ncentre_mode = 'r'\n{limits}"), half()),
        ["G3 X0 Y10 R10 F1000", "G3 X-10 Y0 R10"]
    );
}

/// The absolute form writes the centre's own coordinates in I, J and K,
/// with the same blocks (Mach3 and Centroid, by a controller setting).
#[test]
fn ijk_absolute_writes_the_centre() {
    let cfg = "[arcs]\ncentre_mode = 'ijk_absolute'\nmax_sweep_deg = { ijk_absolute = 360 }";
    let quarter = turn([5.0, 6.0], 10.0, 0.0, Q);
    assert_eq!(motion_lines(cfg, quarter), ["G3 X5 Y16 I5 J6 F1000"]);
    // In the XZ plane: I and K.
    let xz = arc_result(
        [15.0, 2.0, -3.0],
        [5.0, 2.0, -13.0],
        [5.0, 2.0, -3.0],
        [0.0, 1.0, 0.0],
        Q,
        false,
    );
    assert_eq!(motion_lines(cfg, xz), ["G3 X5 Z-13 I5 K-3 F1000"]);
}

/// The option `arc_form` chooses the form where it is a setting of the
/// controller; a machine sets its value.
#[test]
fn the_arc_form_option_chooses_the_form() {
    let declared = "[arcs]
max_sweep_deg = { ijk_absolute = 360 }
[options.arc_form]
type = 'choice'
choices = ['ijk_incremental', 'ijk_absolute']
default = 'ijk_incremental'
help = 'As the controller is set.'
";
    let quarter = || turn([5.0, 6.0], 10.0, 0.0, Q);
    assert_eq!(
        motion_lines(declared, quarter()),
        ["G3 X5 Y16 I-10 J0 F1000"]
    );
    assert_eq!(
        motion_lines(&format!("{declared}value = 'ijk_absolute'"), quarter()),
        ["G3 X5 Y16 I5 J6 F1000"]
    );
}

/// Near 180 degrees the centre a controller solves from R moves far for a
/// rounding of R: 0.04 mm off here, or no centre at all. Such an arc is
/// split further than the limit asks, until it is within the tolerance.
#[test]
fn an_r_arc_near_a_half_turn_is_split_until_it_meets_the_tolerance() {
    let cfg = "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 180 }";
    for (r, from) in [(10.0, 0.5 * Q), (7.123_456, 0.3), (12.000_4, 1.1)] {
        let out = motion_lines(cfg, turn([0.0; 2], r, from, 2.0 * Q));
        assert_eq!(out.len(), 2, "{r}: {out:?}");
        let mut at = [r * libm::cos(from), r * libm::sin(from)];
        for l in &out {
            let word = |c: char| -> f64 {
                let w = l.split(' ').find(|w| w.starts_with(c)).unwrap();
                w[1..].parse().unwrap()
            };
            let (end, rad) = ([word('X'), word('Y')], word('R'));
            // Solved as a controller does: the middle of the arc is at `r`.
            let half = [(end[0] - at[0]) / 2.0, (end[1] - at[1]) / 2.0];
            let h2 = half[0] * half[0] + half[1] * half[1];
            let mid = [at[0] + half[0], at[1] + half[1]];
            let up = (mid[0] * mid[0] + mid[1] * mid[1]).sqrt();
            let sagitta = rad - (rad * rad - h2).sqrt();
            assert!((up + sagitta - r).abs() < 0.01, "{r}: {l}");
            at = end;
        }
    }
    // A half turn whose ends and radius round exactly stays one arc.
    assert_eq!(
        motion_lines(cfg, turn([0.0; 2], 10.0, 0.0, 2.0 * Q)).len(),
        1
    );
}

/// Where no split meets the tolerance, posting stops and names the
/// toolpath: an R of whole millimetres cannot say 0.4.
#[test]
fn an_r_arc_that_no_split_brings_within_the_tolerance_is_refused() {
    let cfg = "[arcs]\ncentre_mode = 'r'\nmax_sweep_deg = { r = 90 }\n[words.R]\ndecimals = 0";
    let e = post(
        &job(vec![toolpath("A", 1, turn([0.0; 2], 0.4, 0.0, Q))]),
        &compiled_stack(&[ARCS, cfg]),
    )
    .unwrap_err();
    let EmitError::Refused {
        toolpath,
        capability,
        ..
    } = &e
    else {
        panic!("{e}")
    };
    assert_eq!(*capability, Capability::ArcForm);
    assert!(format!("{toolpath:?}").contains('A'), "{e}");
    assert!(e.to_string().contains("words.R.decimals"), "{e}");
}

/// Helixes in each plane the post declares: the centre words of the plane
/// and the move along its axis. The others are lines, with a warning.
#[test]
fn helixes_in_the_planes_the_post_declares() {
    const HELIX: &str = "[helix]
enabled = true
planes = ['XY', 'XZ']
[blocks.helix_cw]
lines = ['G2 [X] [Y] [Z] [I] [J] [K] [R] F[F]']
[blocks.helix_ccw]
lines = ['G3 [X] [Y] [Z] [I] [J] [K] [R] F[F]']";
    let xz = || {
        arc_result(
            [10.0, 0.0, 0.0],
            [0.0, 2.0, -10.0],
            [0.0; 3],
            [0.0, 1.0, 0.0],
            Q,
            true,
        )
    };
    assert_eq!(motion_lines(HELIX, xz()), ["G3 X0 Y2 Z-10 I-10 K0 F1000"]);
    let w = warnings_of(
        &[ARCS, HELIX, "[helix]\nplanes = ['XY']"],
        vec![toolpath("A", 1, xz())],
    );
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].kind, WarningKind::HelixesAsLines);
}

#[test]
fn rejected_arcs_linearized() {
    let r = || {
        arc_result(
            [10.0, 0.0, 0.0],
            [0.0, 10.0, 0.0],
            [0.0; 3],
            [0.0, 0.0, 1.0],
            Q,
            false,
        )
    };
    let l = motion_lines("[arcs]\nmin_radius = 20.0", r());
    assert!(
        l.len() > 5 && l.iter().all(|x| x.starts_with("G1")),
        "{l:?}"
    );
    let l = motion_lines("[arcs]\nplanes = ['XZ']", r());
    assert!(l.iter().all(|x| x.starts_with("G1")), "{l:?}");
    // A plane that is not principal is always linearized.
    let s = std::f64::consts::FRAC_1_SQRT_2;
    let l = motion_lines(
        "",
        arc_result(
            [s * 10.0, -s * 10.0, 0.0],
            [0.0, 0.0, 10.0],
            [0.0; 3],
            [s, s, 0.0],
            Q,
            false,
        ),
    );
    assert!(l.iter().all(|x| x.starts_with("G1")), "{l:?}");
}

#[test]
fn helix_as_arc_with_axial_word() {
    let r = || {
        arc_result(
            [10.0, 0.0, 0.0],
            [0.0, 10.0, -1.0],
            [0.0; 3],
            [0.0, 0.0, 1.0],
            Q,
            true,
        )
    };
    let on = "[helix]\nenabled = true\n[blocks.helix_cw]\nlines=['G2 [X] [Y] [Z] [I] [J] F[F]']\n[blocks.helix_ccw]\nlines=['G3 [X] [Y] [Z] [I] [J] F[F]']";
    assert_eq!(motion_lines(on, r()), ["G3 X0 Y10 Z-1 I-10 J0 F1000"]);
    assert!(motion_lines("", r()).iter().all(|x| x.starts_with("G1")));
}

/// Parses `G2`/`G3` lines and checks the controller radius check against the
/// position the controller holds (spec 05 §5.8 rule 3).
fn check_arcs(text: &str, tol: f64) -> usize {
    let mut pos = [0.0f64; 2];
    let mut arcs = 0;
    for line in text.lines() {
        let mut w: BTreeMap<char, f64> = BTreeMap::new();
        for t in line.split_whitespace() {
            let mut cs = t.chars();
            if let (Some(c), Ok(v)) = (cs.next(), cs.as_str().parse::<f64>()) {
                w.insert(c, v);
            }
        }
        let g = w.get(&'G').copied();
        if matches!(g, Some(2.0) | Some(3.0)) {
            let e = [
                w.get(&'X').copied().unwrap_or(pos[0]),
                w.get(&'Y').copied().unwrap_or(pos[1]),
            ];
            let c = [
                pos[0] + w.get(&'I').copied().unwrap_or(0.0),
                pos[1] + w.get(&'J').copied().unwrap_or(0.0),
            ];
            let err = (libm::hypot(c[0] - pos[0], c[1] - pos[1])
                - libm::hypot(c[0] - e[0], c[1] - e[1]))
            .abs();
            assert!(err <= tol + 1e-9, "{line}: radius error {err}");
            arcs += 1;
        }
        if matches!(g, Some(0.0) | Some(1.0) | Some(2.0) | Some(3.0)) {
            pos = [
                w.get(&'X').copied().unwrap_or(pos[0]),
                w.get(&'Y').copied().unwrap_or(pos[1]),
            ];
        }
    }
    arcs
}

proptest::proptest! {
    #![proptest_config(proptest::prelude::ProptestConfig::with_cases(64))]
    #[test]
    fn rounded_arcs_pass_radius_check_or_are_linearized(
        cx in -50.0f64..50.0, cy in -50.0f64..50.0, r in 0.05f64..200.0,
        t0 in 0.0f64..6.3, sweep in -6.25f64..6.25, d in 0u32..4,
    ) {
        proptest::prop_assume!(sweep.abs() > 0.01);
        let a = [cx + r * libm::cos(t0), cy + r * libm::sin(t0), 0.0];
        let b = [cx + r * libm::cos(t0 + sweep), cy + r * libm::sin(t0 + sweep), 0.0];
        let res = arc_result(a, b, [cx, cy, 0.0], [0.0, 0.0, 1.0], sweep, false);
        let extra = format!("[words.X]\ndecimals={d}\n[words.Y]\ndecimals={d}\n[words.I]\ndecimals={d}\n[words.J]\ndecimals={d}");
        let c = compiled_stack(&[ARCS, &extra]);
        // Rapid to the start first so the controller position is known.
        let lead = result([a[0], a[1], 5.0], &[(Motion::Rapid, FeedRef::Rapid, a)]);
        let out = post(&job(vec![toolpath("L", 1, lead), toolpath("A", 1, res)]), &c).unwrap();
        check_arcs(&out.files[0], 0.002);
    }
}

// --- rotary, cycles, markers, compensation, limits (Task 8) -----------------

fn ax(x: f64, y: f64, z: f64, a: Option<f64>) -> AxisPos {
    AxisPos {
        xyz: Point3::new(x, y, z),
        a,
        b: None,
    }
}

fn one_pass(segs: Vec<Segment>) -> Arc<ToolpathResult> {
    Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap())
}

const ROTARY: &str = "[dialect]\nadd_axes = ['A']\n[rotary]\nenabled = true\n[words.A]\nprefix = 'A'\nwhen = 'changed'\n[blocks.rapid]\nlines = ['G0 [X] [Y] [Z] [A]']\n[blocks.rotary]\nlines = ['G1 [X] [A] F[F]']";

fn half_turn_then_line() -> Arc<ToolpathResult> {
    let m = MotionInfo::new(Motion::Cut, FeedRef::Cut, 0.01);
    let (a, b) = (
        ax(0.0, 0.0, 10.0, Some(0.0)),
        ax(0.0, 0.0, 10.0, Some(180.0)),
    );
    let c = ax(5.0, 0.0, 10.0, Some(180.0));
    one_pass(vec![
        Segment::Rotary {
            a,
            b,
            radius: 10.0,
            m,
        },
        Segment::Line { a: b, b: c, m },
    ])
}

fn all_lines(extra: &[&str], r: Arc<ToolpathResult>) -> Vec<String> {
    let out = post(&job(vec![toolpath("A", 1, r)]), &compiled_stack(extra)).unwrap();
    lines(&out).iter().map(|s| s.to_string()).collect()
}

fn after<'a>(l: &'a [String], marker: &str) -> &'a [String] {
    let i = l.iter().position(|x| x == marker).unwrap();
    &l[i + 1..]
}

#[test]
fn rotary_feed_methods() {
    let deg = all_lines(
        &[ROTARY, "[feed]\nrotary_method = 'degrees'"],
        half_turn_then_line(),
    );
    // 180° split at 90° per line; F = 1000 / 10 · 180/π deg/min.
    assert_eq!(
        &after(&deg, "G0 X0 Y0 A0")[..3],
        ["G1 A90 F5730", "G1 A180", "G1 X5 F1000"]
    );

    // Each 90° piece is 5π mm long: F = 1000 / 15.708 per minute, with a
    // decimal more than the post's F has (#116). It is the default.
    for extra in [
        &[ROTARY][..],
        &[ROTARY, "[feed]\nrotary_method = 'inverse_time'"],
    ] {
        let inv = all_lines(extra, half_turn_then_line());
        assert_eq!(
            &after(&inv, "G0 X0 Y0 A0")[..5],
            ["G93", "G1 A90 F63.7", "G1 A180 F63.7", "G94", "G1 X5 F1000"]
        );
    }

    let lin = all_lines(
        &[ROTARY, "[feed]\nrotary_method = 'linear_only'"],
        half_turn_then_line(),
    );
    assert_eq!(
        &after(&lin, "G0 X0 Y0 A0")[..2],
        ["G1 A90 F1000", "G1 A180"]
    );

    let r = post(
        &job(vec![toolpath("A", 1, half_turn_then_line())]),
        &compiled(""),
    );
    assert!(matches!(r, Err(EmitError::Refused { .. })));
}

/// Codes that stand in the post's own blocks (the machine has none) are
/// written in the same places as the machine's.
#[test]
fn indexed_setups_clamp_and_unclamp() {
    let c = compiled(
        "[dialect]\nadd_axes=['A']\n[blocks.rotary_index]\nlines=['G0 A[INDEX_A]']\n[blocks.rotary_clamp]\nlines=['M10']\n[blocks.rotary_unclamp]\nlines=['M11']",
    );
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    let s0 = j.setups[0].clone();
    j.setups = vec![
        SetupJob {
            kind: SetupKind::Indexed,
            index_a: Some(0.0),
            ..s0.clone()
        },
        SetupJob {
            kind: SetupKind::Indexed,
            index_a: Some(90.0),
            ..s0.clone()
        },
        SetupJob {
            kind: SetupKind::Rotary,
            ..s0
        },
    ];
    let out = post(&j, &c).unwrap();
    let seq: Vec<&str> = lines(&out)
        .into_iter()
        .filter(|l| l.starts_with("M1") || l.starts_with("G0 A"))
        .collect();
    assert_eq!(seq, ["M11", "G0 A0", "M10", "M11", "G0 A90", "M10"]);
}

#[test]
fn turns_retract_to_the_turn_height_once_the_tool_has_moved() {
    let c = compiled(
        "[dialect]\nadd_axes=['A']\n[blocks.rotary_index]\nlines=['G0 A[INDEX_A]']\n[blocks.rotary_unclamp]\nlines=['M11']",
    );
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    let s0 = SetupJob {
        turn_z: Some(42.5),
        approach: None,
        ..j.setups[0].clone()
    };
    j.setups = vec![
        SetupJob {
            kind: SetupKind::Indexed,
            index_a: Some(0.0),
            ..s0.clone()
        },
        SetupJob {
            kind: SetupKind::Indexed,
            index_a: Some(180.0),
            ..s0.clone()
        },
        SetupJob {
            kind: SetupKind::Rotary,
            ..s0
        },
    ];
    let out = post(&j, &c).unwrap();
    let l = lines(&out);
    let at = |s: &str| l.iter().position(|x| *x == s).unwrap();
    // Before the first index too (#170): the tool may stand on the part.
    // Its length is known only after the first tool change.
    assert_eq!(l.iter().filter(|x| **x == "G0 Z42.5").count(), 3, "{l:?}");
    let up = at("G0 Z42.5");
    assert!(at("T1 M6") < up);
    assert_eq!(l[up..up + 4], ["G0 Z42.5", "M11", "G0 A0", "G0 X0 Y0"]);
    assert_eq!(
        l[at("G0 A180") - 2..at("G0 A180")],
        ["G0 Z42.5", "M11"],
        "{l:?}"
    );
    // The rotary Setup retracts before its first move.
    let last = l.iter().rposition(|x| *x == "G0 Z42.5").unwrap();
    assert!(at("G0 A180") < last, "{l:?}");
    assert!(l[last + 1..].iter().any(|x| x.starts_with("G0 X")), "{l:?}");

    // Without a turn height nothing is added.
    for s in &mut j.setups {
        s.turn_z = None;
    }
    let out = post(&j, &c).unwrap();
    assert!(!lines(&out).contains(&"G0 Z42.5"));
}

/// From one Setup to the next over the fixtures of both (#158): up before
/// anything else, across, and only then down.
#[test]
fn the_way_to_the_next_setup_goes_up_across_and_down() {
    let run = |body: &str, approach| {
        let mut j = job(vec![toolpath("A", 1, pocket())]);
        j.machine.homed = true;
        let next = SetupJob {
            approach,
            ..j.setups[0].clone()
        };
        j.setups.push(next);
        post(&j, &builtin("fluut/gcode", body)).unwrap()
    };
    // The lines with a move from the end of the first Setup on, up to the
    // first cut.
    let way = |out: &PostOutput| -> Vec<String> {
        let l = lines(out);
        let end = l.iter().position(|x| *x == "G54").unwrap() + 1;
        let next = end + l[end..].iter().position(|x| *x == "G54").unwrap();
        l[next - 2..]
            .iter()
            .take_while(|x| !x.starts_with("G1"))
            .filter(|x| x.starts_with("G0") || x.starts_with("G53"))
            .map(|x| (*x).to_owned())
            .collect()
    };
    // The first toolpath starts at Z 10, and its first rapid goes to 5.
    assert_eq!(way(&run("", None)), ["G0 Z5", "G0 X0 Y0 Z10", "G0 Z5"]);
    let over = way(&run("", Some(Approach::Over(42.5))));
    assert_eq!(over, ["G0 Z5", "G0 Z42.5", "G0 X0 Y0", "G0 Z10", "G0 Z5"]);
    let top = run("", Some(Approach::Top));
    assert!(other_warnings(&top).is_empty(), "{:?}", top.warnings);
    let top = way(&top);
    assert_eq!(top, ["G53 G0 Z0", "G0 X0 Y0", "G0 Z10", "G0 Z5"]);
    // After a tool change or a stop nobody knows where the tool is: up again.
    let changed = |homed, approach| {
        let mut j = job(vec![toolpath("A", 1, pocket())]);
        j.machine.homed = homed;
        j.setups.push(SetupJob {
            approach: Some(approach),
            ..job(vec![toolpath("B", 2, pocket())]).setups[0].clone()
        });
        way(&post(&j, &builtin("fluut/gcode", "")).unwrap())
    };
    assert_eq!(
        changed(false, Approach::Over(42.5))[1..],
        ["G0 Z42.5", "G0 Z42.5", "G0 X0 Y0", "G0 Z10", "G0 Z5"]
    );
    assert_eq!(
        changed(true, Approach::Over(42.5))[1..],
        ["G0 Z42.5", "G53 G0 Z0", "G0 X0 Y0", "G0 Z10", "G0 Z5"]
    );
    // Not homed: the highest safe Z of the program (5 here) before the
    // change, and the start of the toolpath after it.
    assert_eq!(
        changed(false, Approach::Top),
        ["G0 Z5", "G0 Z10", "G0 X0 Y0", "G0 Z5"]
    );
    assert_eq!(
        changed(true, Approach::Top),
        ["G53 G0 Z0", "G53 G0 Z0", "G0 X0 Y0", "G0 Z10", "G0 Z5"]
    );
    // Without machine coordinates: the program's highest Z, with a warning.
    let out = run("[machine_moves]\ng53 = false", Some(Approach::Top));
    assert!(!out.files[0].contains("G53"), "{}", out.files[0]);
    let w: Vec<_> = out
        .warnings
        .iter()
        .filter(|w| format!("{w:?}").contains("post-reason-retract-setup"))
        .collect();
    assert_eq!(w.len(), 1, "{:?}", out.warnings);
    assert_eq!(w[0].kind, WarningKind::RetractsInWorkCoordinates);
}

const DRILL: &str = "[blocks.cycle_drill]\nlines = ['[CYCLE_RETURN] G81 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] F[F]']\n[blocks.cycle_point]\nlines = ['[X] [Y]']\n[blocks.cycle_end]\nlines = ['G80']";

fn holes(kind: CycleKind, peck: Option<f64>) -> Arc<ToolpathResult> {
    let m = MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01);
    let r = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01);
    let cycle = CycleParams {
        kind,
        top_z: 0.0,
        depth_z: -5.0,
        retract_z: 2.0,
        peck,
        dwell_s: None,
    };
    let mut segs = vec![Segment::Line {
        a: ax(0.0, 0.0, 10.0, None),
        b: ax(0.0, 0.0, 2.0, None),
        m: r,
    }];
    for (i, x) in [0.0, 10.0, 20.0].into_iter().enumerate() {
        if i > 0 {
            segs.push(Segment::Line {
                a: ax(x - 10.0, 0.0, 2.0, None),
                b: ax(x, 0.0, 2.0, None),
                m: r,
            });
        }
        segs.push(Segment::Cycle {
            at: ax(x, 0.0, 2.0, None),
            cycle,
            m,
        });
    }
    segs.push(Segment::Line {
        a: ax(20.0, 0.0, 2.0, None),
        b: ax(20.0, 0.0, 10.0, None),
        m: r,
    });
    one_pass(segs)
}

#[test]
fn native_cycles_hold_back_links() {
    let l = all_lines(&[DRILL], holes(CycleKind::Drill, None));
    assert_eq!(
        &after(&l, "G0 Z2")[..5],
        ["G99 G81 Z-5 R2 F300", "X10", "X20", "G80", "G0 X20 Y0 Z10"]
    );
}

#[test]
fn expanded_cycles() {
    let l = all_lines(&[], holes(CycleKind::Drill, None));
    assert_eq!(&after(&l, "G0 Z2")[..3], ["G1 Z-5 F300", "G0 Z2", "G0 X10"]);
    let l = all_lines(&[], holes(CycleKind::Peck, Some(2.0)));
    assert_eq!(
        &after(&l, "G0 Z2")[..9],
        [
            "G1 Z-2 F300",
            "G0 Z2",
            "Z-1.5",
            "G1 Z-4",
            "G0 Z2",
            "Z-3.5",
            "G1 Z-5",
            "G0 Z2",
            "X10"
        ]
        .map(|x| x.to_owned())
        .map(|x| if x.starts_with('Z') || x.starts_with('X') {
            format!("G0 {x}")
        } else {
            x
        })
    );
    let r = post(
        &job(vec![toolpath("A", 1, holes(CycleKind::Tap, None))]),
        &compiled(""),
    );
    assert!(matches!(r, Err(EmitError::Refused { .. })));
}

#[test]
fn markers() {
    let m = |kind| Segment::Marker { kind };
    let r = one_pass(vec![
        m(MarkerKind::Stop),
        m(MarkerKind::Comment("check clamps".into())),
        m(MarkerKind::Dwell(1.5)),
    ]);
    let nc = "[blocks.manual_nc]\nlines = [{when = \"marker.kind == 'stop'\", line = 'M0'}, {when = \"marker.kind == 'comment'\", line = '([COMMENT])'}, {when = \"marker.kind == 'dwell'\", line = 'G4 P[DWELL]'}]";
    let l = all_lines(&[nc], r.clone());
    // A toolpath of markers only (`manual_nc`) emits the markers and no
    // tool change or toolpath blocks (D15b §7).
    let i = l.iter().position(|x| x == "M0").unwrap();
    assert_eq!(&l[i..i + 3], ["M0", "(check clamps)", "G4 P1.5"]);
    assert!(!l.iter().any(|x| x == "(A)" || x.contains("M6")), "{l:?}");
    let out = post(&job(vec![toolpath("A", 1, r)]), &compiled("")).unwrap();
    assert_eq!(out.warnings.len(), 1);
    assert_eq!(
        out.warnings[0].summary(),
        "manual NC items left out: 3 items in 1 toolpath"
    );
}

#[test]
fn cutter_comp_around_pass() {
    let mut res = (*pocket()).clone();
    let passes: Vec<Pass> = res
        .passes()
        .iter()
        .cloned()
        .map(|p| p.with_comp(fluut_path::CompSide::Left))
        .collect();
    res = ToolpathResult::new(passes).unwrap();
    let l = all_lines(
        &["[blocks.cutter_comp_left]\nlines=['G41 D[T]']\n[blocks.cutter_comp_off]\nlines=['G40']"],
        Arc::new(res),
    );
    // The rapid to the start comes before compensation is switched on.
    assert_eq!(&after(&l, "(A)")[..3], ["G0 Z10", "G0 X0 Y0", "G41 D1"]);
    let g40 = l.iter().position(|x| x == "G40").unwrap();
    assert_eq!(l[g40 - 1], "G0 Z5");
}

/// After the lead-out the tool stands beside the programmed point. The control
/// takes that back with the next move in X or Y, LinuxCNC with the next move of
/// any kind. So the tool goes up along Z alone before `G40`, and across after
/// it (#198).
#[test]
fn the_tool_goes_up_before_the_compensation_ends() {
    use FeedRef as F;
    use Motion as M;
    let comp = "[blocks.cutter_comp_left]\nlines=['G41 D[T]']\n\
                [blocks.cutter_comp_right]\nlines=['G42 D[T]']\n\
                [blocks.cutter_comp_off]\nlines=['G40']";
    type To = (Motion, FeedRef, [f64; 3]);
    let of = |start: [f64; 3], passes: &[(Option<CompSide>, &[To])]| {
        let mut at = start;
        let passes = passes.iter().map(|(side, moves)| {
            let r = result(at, moves);
            at = moves[moves.len() - 1].2;
            let segs = r.segments().cloned().collect();
            let p = Pass::new(PassKind::Cut, segs);
            side.map_or(p.clone(), |s| p.with_comp(s))
        });
        Arc::new(ToolpathResult::new(passes.collect()).unwrap())
    };
    let left = Some(CompSide::Left);
    let into: &[To] = &[(M::Plunge, F::Plunge, [0.0, 0.0, -1.0])];
    let cut: &[To] = &[
        (M::LeadIn, F::Cut, [9.0, 0.0, -1.0]),
        (M::Cut, F::Cut, [9.0, 5.0, -1.0]),
    ];
    let from = |l: &[String], n: usize| -> Vec<String> {
        let i = l.iter().position(|x| x == "G1 Y5").unwrap();
        l[i + 1..].iter().take(n).cloned().collect()
    };
    // The retract.
    let up: &[To] = &[(M::Retract, F::Rapid, [9.0, 5.0, 3.0])];
    let r = of([0.0, 0.0, 5.0], &[(None, into), (left, cut), (None, up)]);
    let l = all_lines(&[comp], r.clone());
    assert_eq!(from(&l, 3), ["G0 Z3", "G40", "G0 X9 Y5 Z3"]);
    // It starts with a line at depth that has X and Y.
    let on = l.iter().position(|x| x == "G41 D1").unwrap();
    assert_eq!(l[on + 1], "G1 X9 Y0 Z-1 F1000");
    // A move at the same depth, and a pass that goes on there: up, across,
    // and down at the feed of a plunge.
    let there = ["G0 Z5", "G40", "G0 X9 Y5", "G1 Z-1 F300"];
    for side in [None, left, Some(CompSide::Right)] {
        let on: &[To] = &[(M::Cut, F::Cut, [20.0, 5.0, -1.0])];
        let r = of([0.0, 0.0, 5.0], &[(None, into), (left, cut), (side, on)]);
        assert_eq!(from(&all_lines(&[comp], r), 4), there, "{side:?}");
    }
    // The end of the toolpath: before the end, the next toolpath and a tool
    // change.
    let end = of([0.0, 0.0, 5.0], &[(None, into), (left, cut)]);
    assert_eq!(from(&all_lines(&[comp], end.clone()), 2), ["G0 Z5", "G40"]);
    let post_two = |tool: u32| -> Vec<String> {
        let tps = vec![
            toolpath("A", 1, end.clone()),
            toolpath("B", tool, r.clone()),
        ];
        let out = post(&job(tps), &compiled_stack(&[comp])).unwrap();
        lines(&out).iter().map(|s| s.to_string()).collect()
    };
    let next = post_two(1);
    assert_eq!(from(&next, 2), ["G0 Z5", "G40"]);
    assert_eq!(&after(&next, "(B)")[..2], ["G0 X0 Y0", "G0 Z5"]);
    assert_eq!(from(&post_two(2), 2), ["G0 Z5", "G40"]);
}

/// A post must have the block for the side and the one that ends it (#156).
#[test]
fn cutter_comp_needs_its_blocks() {
    let passes = pocket().passes().to_vec().into_iter();
    let res = passes.map(|p| p.with_comp(fluut_path::CompSide::Left));
    let res = Arc::new(ToolpathResult::new(res.collect()).unwrap());
    let left = "[blocks.cutter_comp_left]\nlines=['G41 D[T]']\n";
    let right = "[blocks.cutter_comp_right]\nlines=['G42 D[T]']\n";
    let off = "[blocks.cutter_comp_off]\nlines=['G40']\n";
    for blocks in [
        String::new(),
        left.into(),
        off.into(),
        format!("{right}{off}"),
    ] {
        let r = post(
            &job(vec![toolpath("A", 1, res.clone())]),
            &compiled_stack(&[&blocks]),
        );
        assert!(
            matches!(
                r,
                Err(EmitError::Refused {
                    capability: Capability::CutterComp,
                    ..
                })
            ),
            "{blocks}"
        );
    }
}

#[test]
fn long_lines_split() {
    let l = all_lines(&["[output]\nmax_segment_length = 3.0"], pocket());
    // The 10 mm cut becomes 4 lines of 2.5 mm.
    let i = l.iter().position(|x| x == "G1 Z-1").unwrap();
    assert_eq!(
        &l[i + 1..i + 5],
        ["G1 X2.5 F1000", "G1 X5", "G1 X7.5", "G1 X10"]
    );
}

#[test]
fn files_split_after_a_retract() {
    let passes: Vec<Pass> = (0..6).map(|_| pocket().passes()[0].clone()).collect();
    // Make the passes continuous: each pocket pass starts at Z10 and ends at
    // (10, 5, 5); join them with a link pass.
    let mut all = Vec::new();
    for (i, p) in passes.into_iter().enumerate() {
        if i > 0 {
            all.push(Pass::new(
                PassKind::Link,
                vec![Segment::Line {
                    a: ax(10.0, 5.0, 5.0, None),
                    b: ax(0.0, 0.0, 10.0, None),
                    m: MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01),
                }],
            ));
        }
        all.push(p);
    }
    let r = Arc::new(ToolpathResult::new(all).unwrap());
    let out = post(
        &job(vec![toolpath("A", 1, r)]),
        &compiled("[output]\nmax_file_size = 150"),
    )
    .unwrap();
    assert!(out.files.len() > 1, "{:?}", out.files);
    for f in &out.files {
        assert!(f.starts_with("(FluutCAM"));
        assert!(f.contains("%\nG21 G90\n"));
        assert!(f.ends_with("M30\n%\n"));
    }
    // Every file after the first restarts the spindle.
    assert!(out.files[1].contains("M3 S12000"));
    assert!(out.line_map.iter().any(|e| e.file == 1));
    for e in &out.line_map {
        assert!(
            out.files[e.file]
                .lines()
                .nth(e.line)
                .unwrap()
                .starts_with('G')
        );
    }
}

#[test]
fn header_sees_the_first_toolpath_and_home_z_is_the_highest_safe_z() {
    let mut b = toolpath("B rough", 2, pocket());
    b.safe_z = 12.5;
    let j = job(vec![toolpath("A", 1, pocket()), b]);
    let c = compiled(
        "[blocks.header]\nlines = ['T[T] ([TOOLNAME]) S[S] ([TOOLPATH_NAME])', 'G0 Z[ZH] X[XH]']",
    );
    let out = post(&j, &c).unwrap();
    let l = lines(&out);
    assert_eq!(l[2], "T1 (flat 1) S12000 (A)");
    assert_eq!(l[3], "G0 Z12.5 X0");
}

#[test]
fn line_number_placeholder_counts_its_own_lines() {
    let c = compiled(
        "[line_numbering]\nstart = 0\nincrement = 10\nmaximum = 20\n\
         [words.N]\nprefix = 'N'\ndecimals = 0\npad_width = 3\n\
         [blocks.header]\nlines = ['%', '[N]G21']\n\
         [blocks.rapid]\nlines = ['[N] G0 [X] [Y] [Z]']",
    );
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    let l = lines(&out);
    assert_eq!(&l[2..4], ["%", "N000G21"]);
    // Rapids number from 10; a rapid whose words are all unchanged is
    // dropped and uses no number; after the maximum, back to the start.
    let rapids: Vec<&str> = l.iter().copied().filter(|x| x.contains("G0")).collect();
    assert_eq!(
        rapids,
        ["N010 G0 Z10", "N020 G0 X0 Y0", "N000 G0 Z5", "N010 G0 Z5"]
    );
}

#[test]
fn substitute_values_changes_only_user_text() {
    let c = compiled(
        "[output.substitute_values]\n'(' = '{'\n')' = '}'\n\
         [blocks.toolpath_start]\nlines = ['([TOOLPATH_NAME] [LBRACKET]x[RBRACKET])']",
    );
    let out = post(&job(vec![toolpath("Rough (6 mm)", 1, pocket())]), &c).unwrap();
    assert!(lines(&out).contains(&"(Rough {6 mm} [x])"));
}

#[test]
fn state_moved_is_false_until_the_first_motion_line() {
    let c = compiled(
        "[blocks.first_rapid]\nlines = [\
         { when = '!state.moved', line = 'G0 [X] [Y]' }, { when = '!state.moved', line = 'G0 [Z]' },\
         { when = 'state.moved', line = 'G0 [X] [Y] [Z]' }]",
    );
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "(A)").unwrap();
    // The rise has no X and Y: that line only sets the motion mode.
    assert_eq!(&l[i + 1..i + 5], ["G0", "G0 Z10", "G0 X0 Y0", "G0 Z5"]);
}

#[test]
fn first_block_starts_again_when_the_feed_changes() {
    let c = compiled(
        "[blocks.first_feed]\nlines = ['G1 [X] [Y] [Z] F[F]']\n\
         [blocks.feed]\nlines = ['G1 [X] [Y] [Z]']",
    );
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "G1 Z-1 F300").unwrap();
    // The plunge has no block of its own, so it is a feed move at the
    // plunge feed; the cut after it changes the feed and starts again.
    assert_eq!(&l[i..i + 3], ["G1 Z-1 F300", "G1 X10 F1000", "G1 Y5"]);
}

#[test]
fn rotary_post_without_index_block_turns_with_a_rapid() {
    let c = compiled_stack(&[ROTARY]);
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    let s0 = j.setups[0].clone();
    j.setups = vec![
        s0.clone(),
        SetupJob {
            kind: SetupKind::Indexed,
            index_a: Some(90.0),
            ..s0
        },
    ];
    let out = post(&j, &c).unwrap();
    assert!(lines(&out).contains(&"G0 A90"), "{:?}", lines(&out));
}

/// A quarter arc in XY from (10, 0) to (0, 10), or a helix down by 1.
fn quarter(helix: bool) -> Arc<ToolpathResult> {
    let z = if helix { -1.0 } else { 0.0 };
    arc_result(
        [10.0, 0.0, 0.0],
        [0.0, 10.0, z],
        [0.0; 3],
        [0.0, 0.0, 1.0],
        Q,
        helix,
    )
}

fn warnings_of(extra: &[&str], tps: Vec<ToolpathJob>) -> Vec<PostWarning> {
    post(&job(tps), &compiled_stack(extra)).unwrap().warnings
}

#[test]
fn arcs_the_post_cannot_write_become_lines_with_a_warning() {
    let one = |extra: &str| warnings_of(&[ARCS, extra], vec![toolpath("A", 1, quarter(false))]);
    // Written as an arc: no warning.
    assert!(one("").is_empty());
    let w = one(
        "[arcs]\nenabled = false\n[blocks.arc_cw]\nmode = 'remove'\n[blocks.arc_ccw]\nmode = 'remove'",
    );
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].kind, WarningKind::ArcsAsLines);
    assert_eq!(
        w[0].summary(),
        "arcs written as lines: 1 move in 1 toolpath"
    );
    assert_eq!(
        w[0].details(),
        ["Setup \"Top\", toolpath \"A\": 1 move; the post writes no arcs (arcs.enabled = false)"]
    );
    let w = one("[arcs]\nplanes = ['XZ']");
    assert!(
        w[0].details()[0].ends_with("the post writes no arcs in the XY plane (arcs.planes)"),
        "{w:?}"
    );
    let w = one("[arcs]\nmin_radius = 20.0");
    assert!(
        w[0].details()[0].ends_with("the radius is below arcs.min_radius"),
        "{w:?}"
    );
    let w = one("[arcs]\nmax_radius = 5.0");
    assert!(
        w[0].details()[0].ends_with("the radius is above arcs.max_radius"),
        "{w:?}"
    );
}

#[test]
fn helixes_the_post_cannot_write_become_lines_with_a_warning() {
    let w = warnings_of(&[ARCS], vec![toolpath("A", 1, quarter(true))]);
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].kind, WarningKind::HelixesAsLines);
    assert_eq!(
        w[0].summary(),
        "helixes written as lines: 1 move in 1 toolpath"
    );
    assert!(
        w[0].details()[0].ends_with("the post writes no helixes (helix.enabled = false)"),
        "{w:?}"
    );
    let on = "[helix]\nenabled = true\nplanes = ['XZ']\n[blocks.helix_cw]\nlines=['G2 [X] [Y] [Z] [I] [K] F[F]']\n[blocks.helix_ccw]\nlines=['G3 [X] [Y] [Z] [I] [K] F[F]']";
    let w = warnings_of(&[ARCS, on], vec![toolpath("A", 1, quarter(true))]);
    assert!(
        w[0].details()[0].ends_with("the post writes no helixes in the XY plane (helix.planes)"),
        "{w:?}"
    );
}

#[test]
fn fallbacks_are_grouped_per_kind_over_setups_and_toolpaths() {
    let mut j = job(vec![
        toolpath("A", 1, quarter(false)),
        toolpath("B", 1, quarter(false)),
    ]);
    j.setups.push(SetupJob {
        name: "Bottom".into(),
        toolpaths: vec![
            toolpath("C", 1, quarter(false)),
            toolpath("D", 1, quarter(true)),
        ],
        ..SetupJob::default()
    });
    // Two quarter arcs in toolpath B.
    let next = arc_result(
        [0.0, 10.0, 0.0],
        [-10.0, 0.0, 0.0],
        [0.0; 3],
        [0.0, 0.0, 1.0],
        Q,
        false,
    );
    let segs = [
        quarter(false).passes()[0].segments.clone(),
        next.passes()[0].segments.clone(),
    ]
    .concat();
    let two = ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap();
    j.setups[0].toolpaths[1].result = Arc::new(two);
    let off = "[arcs]\nenabled = false\n[blocks.arc_cw]\nmode = 'remove'\n[blocks.arc_ccw]\nmode = 'remove'";
    let out = post(&j, &compiled_stack(&[ARCS, off])).unwrap();
    let w = &out.warnings;
    assert_eq!(w.len(), 2, "{w:?}");
    assert_eq!(
        w[0].summary(),
        "arcs written as lines: 4 moves in 3 toolpaths"
    );
    assert_eq!(
        w[0].details(),
        [
            "Setup \"Top\", toolpath \"A\": 1 move; the post writes no arcs (arcs.enabled = false)",
            "Setup \"Top\", toolpath \"B\": 2 moves; the post writes no arcs (arcs.enabled = false)",
            "Setup \"Bottom\", toolpath \"C\": 1 move; the post writes no arcs (arcs.enabled = false)",
        ]
    );
    assert_eq!(
        w[1].summary(),
        "helixes written as lines: 1 move in 1 toolpath"
    );
    // The same job posts the same warnings every time.
    assert_eq!(
        post(&j, &compiled_stack(&[ARCS, off])).unwrap().warnings,
        *w
    );
}

#[test]
fn an_unset_dwell_warns_and_a_noop_dwell_is_silent() {
    let spot = |dwell| {
        let mut r = (*holes(CycleKind::Spot, None)).clone();
        let segs = r.passes()[0]
            .segments
            .iter()
            .map(|s| match s {
                Segment::Cycle { at, cycle, m } => Segment::Cycle {
                    at: *at,
                    cycle: CycleParams {
                        dwell_s: dwell,
                        ..*cycle
                    },
                    m: *m,
                },
                s => s.clone(),
            })
            .collect();
        r = ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap();
        vec![toolpath("Spot", 1, Arc::new(r))]
    };
    let w = warnings_of(&[""], spot(Some(0.5)));
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].kind, WarningKind::DwellsDropped);
    assert_eq!(w[0].summary(), "dwells left out: 3 dwells in 1 toolpath");
    assert_eq!(
        w[0].details(),
        ["Setup \"Top\", toolpath \"Spot\": 3 dwells; the post has no `dwell` block"]
    );
    let out = post(
        &job(spot(Some(0.5))),
        &compiled("[blocks.dwell]\nmode = 'noop'"),
    )
    .unwrap();
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
    assert!(!out.files[0].contains("G4"));
}

#[test]
fn refusals_name_the_setup_the_toolpath_and_what_is_missing() {
    let r = post(
        &job(vec![toolpath("Taps", 1, holes(CycleKind::Tap, None))]),
        &compiled(""),
    );
    let Err(e) = r else { panic!("{r:?}") };
    assert!(matches!(
        e,
        EmitError::Refused {
            capability: Capability::Tapping,
            ..
        }
    ));
    assert_eq!(
        e.to_string(),
        "Setup \"Top\", toolpath \"Taps\": cannot post: tapping needs a post with a native tap cycle"
    );
}

#[test]
fn post_definition_warnings_come_first_once() {
    let out = post(
        &job(vec![toolpath("A", 1, quarter(false))]),
        &compiled_stack(&[ARCS, "[arcs]\nplanes = ['XZ']\n[words.X]\ndecimal = 4"]),
    )
    .unwrap();
    let w = &out.warnings;
    assert_eq!(w[0].kind, WarningKind::PostDefinition);
    assert_eq!(w[0].summary(), "post definition: 1 warning");
    assert_eq!(w[0].details(), ["unknown key `words.X.decimal`"]);
    assert_eq!(w[1].kind, WarningKind::ArcsAsLines);
}

/// A program frame: `%` lines, an O number, a start block and an end
/// block, over the base post without its own `%` lines.
const FRAME: &str = r#"
[program]
percent = true
[options.o_number]
type = "number"
default = 0
help = "Program number."
value = 1234
[blocks.program_start]
lines = ["(START)"]
[blocks.header]
lines = ["G21 G90"]
[blocks.footer]
mode = "remove"
[blocks.program_end]
lines = ["M2"]
"#;

#[test]
fn program_frame_order_and_line_numbers() {
    let c = compiled(&format!(
        "{FRAME}\n[line_numbering]\nenabled = true\nstart = 10\nincrement = 10"
    ));
    let out = post(&job(vec![toolpath("Pocket", 1, pocket())]), &c).unwrap();
    let l = lines(&out);
    let v = env!("CARGO_PKG_VERSION");
    assert_eq!(
        &l[..6],
        [
            "%",
            "O1234",
            "N10 (START)",
            &format!("(FluutCAM {v})"),
            "(Post: c)",
            "N20 G21 G90"
        ]
    );
    let n = l.len();
    assert_eq!(&l[n - 3..], ["N130 M5", "N140 M2", "%"]);
}

#[test]
fn o_number_zero_writes_no_o_line_and_words_o_formats_it() {
    let c = compiled_stack(&[FRAME, "[options.o_number]\nvalue = 0"]);
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    assert_eq!(&lines(&out)[..2], ["%", "(START)"]);
    let c = compiled_stack(&[
        FRAME,
        "[options.o_number]\nvalue = 12\n[words.O]\nprefix = 'O'\ndecimals = 0\npad_width = 4",
    ]);
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    assert_eq!(&lines(&out)[..2], ["%", "O0012"]);
}

#[test]
fn a_noop_program_end_writes_nothing() {
    let c = compiled("[blocks.footer]\nlines = ['G0 Z50']\n[blocks.program_end]\nmode = 'noop'");
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap();
    let l = lines(&out);
    assert_eq!(&l[l.len() - 2..], ["M5", "G0 Z50"]);
}

/// Six pocket passes joined by rapid links, so the output can split.
fn long_result() -> Arc<ToolpathResult> {
    let mut all = Vec::new();
    for i in 0..6 {
        if i > 0 {
            all.push(Pass::new(
                PassKind::Link,
                vec![Segment::Line {
                    a: ax(10.0, 5.0, 5.0, None),
                    b: ax(0.0, 0.0, 10.0, None),
                    m: MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01),
                }],
            ));
        }
        all.push(pocket().passes()[0].clone());
    }
    Arc::new(ToolpathResult::new(all).unwrap())
}

#[test]
fn every_split_file_has_the_whole_frame_and_the_next_program_number() {
    let c = compiled(&format!("{FRAME}\n[output]\nmax_file_size = 200"));
    let out = post(&job(vec![toolpath("A", 1, long_result())]), &c).unwrap();
    assert!(out.files.len() > 2, "{:?}", out.files);
    for (k, f) in out.files.iter().enumerate() {
        let want = format!("%\nO{}\n(START)\n(FluutCAM", 1234 + k);
        assert!(f.starts_with(&want), "file {k}: {f}");
        assert!(f.ends_with("\nM2\n%\n"), "file {k}: {f}");
        assert_eq!(f.matches("M2\n").count(), 1, "file {k}: {f}");
    }
}

/// Three toolpaths: tool 1, tool 1 again, tool 2.
fn two_tools() -> PostJob {
    job(vec![
        toolpath("A", 1, pocket()),
        toolpath("B", 1, pocket()),
        toolpath("C", 2, pocket()),
    ])
}

#[test]
fn g43_h_writes_the_tool_length_block_after_each_tool_change() {
    let c = compiled("[blocks.tool_length]\nlines = ['G43 H[T]']");
    let out = post(&two_tools(), &c).unwrap();
    let l = lines(&out);
    for t in [1, 2] {
        let i = l.iter().position(|x| *x == format!("T{t} M6")).unwrap();
        assert_eq!(l[i + 1], format!("G43 H{t}"));
    }
    assert_eq!(l.iter().filter(|x| x.starts_with("G43")).count(), 2);
    // The root's default method writes nothing without the block.
    let out = post(&two_tools(), &compiled("")).unwrap();
    assert!(!out.files[0].contains("G43"));
}

#[test]
fn g43_1_writes_no_length_code_and_posts_several_tools() {
    let c = compiled(
        "[tool_length]\nmethod = 'g43_1'\n\
         [tool_change]\nstyles = ['one_file_per_tool', 'm6_touch_off']",
    );
    let mut j = two_tools();
    j.machine.tool_change = Style::M6TouchOff;
    let out = post(&j, &c).unwrap();
    assert!(out.files[0].contains("T2 M6"));
    assert!(!out.files[0].contains("G43"));
}

#[test]
fn no_length_offset_posts_a_second_tool_with_a_touch_off() {
    let c = compiled(
        "[tool_length]\nmethod = 'none'\n\
         [tool_change]\nstyles = ['one_file_per_tool', 'm6_touch_off']",
    );
    let mut j = two_tools();
    j.machine.tool_change = Style::M6TouchOff;
    let out = post(&j, &c).unwrap();
    assert_eq!(lines(&out).iter().filter(|x| x.ends_with("M6")).count(), 2);
    assert!(!out.files[0].contains("G43"));
    // M6 with the tool table is not offered without one: refused.
    let mut j = two_tools();
    j.machine.tool_change = Style::M6ToolTable;
    match post(&j, &c) {
        Err(EmitError::Refused { capability, .. }) => {
            assert_eq!(capability, Capability::ToolChange);
        }
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_split_file_applies_the_length_offset_again() {
    let c = compiled(
        "[blocks.tool_length]\nlines = ['G43 H[T]']\n[blocks.header]\nlines = ['G21 G49']\n\
         [output]\nmax_file_size = 200",
    );
    let out = post(&job(vec![toolpath("A", 1, long_result())]), &c).unwrap();
    assert!(out.files.len() > 1, "{:?}", out.files);
    for (k, f) in out.files.iter().enumerate() {
        let l: Vec<&str> = f.lines().collect();
        let h = l.iter().position(|x| *x == "G21 G49").unwrap();
        let want = if k == 0 { "T1 M6" } else { "G43 H1" };
        assert_eq!(l[h + 1], want, "file {k}: {f}");
        assert_eq!(l.iter().filter(|x| **x == "G43 H1").count(), 1, "file {k}");
    }
}

#[test]
fn g43_1_and_none_never_repeat_a_length_code_in_a_split_file() {
    let c = compiled(
        "[tool_length]\nmethod = 'g43_1'\n[blocks.header]\nlines = ['G21 G49']\n\
         [output]\nmax_file_size = 200",
    );
    let mut j = job(vec![toolpath("A", 1, long_result())]);
    j.machine.tool_change = Style::OneFilePerTool;
    let out = post(&j, &c).unwrap();
    assert!(out.files.len() > 1);
    assert!(out.files.iter().all(|f| !f.contains("G43")));
}

// ---- Tool change styles (#80) ----

use fluut_model::machine::ToolChangeStyle as Style;

/// Built-in post `id`, with `extra` as a child layer when given.
fn builtin(id: &str, extra: &str) -> CompiledPost {
    let mut s = crate::builtin::builtin_store();
    let mut top = id.to_owned();
    if !extra.is_empty() {
        s.insert_toml(&format!(
            "id = 'test/leaf'\nversion = '1.0'\nextends = '{id}@1'\n{extra}"
        ))
        .unwrap();
        top = "test/leaf".to_owned();
    }
    let r = resolve_post(&s, &DefRef::parse(&top).unwrap(), None).unwrap();
    CompiledPost::compile(Post::load(&r).unwrap()).unwrap()
}

/// Three toolpaths, tools 1, 1 and 2, with the machine's `style`.
fn styled(style: Style) -> PostJob {
    let mut j = job(vec![
        toolpath("A", 1, pocket()),
        toolpath("B", 1, pocket()),
        toolpath("C", 2, pocket()),
    ]);
    j.machine.tool_change = style;
    j.machine.homed = true;
    j
}

/// The warnings but the one that the machine must be homed.
fn other_warnings(out: &PostOutput) -> Vec<&PostWarning> {
    let homed = |w: &&PostWarning| w.kind != WarningKind::MachineCoordinates;
    out.warnings.iter().filter(homed).collect()
}

fn file_lines(out: &PostOutput, i: usize) -> Vec<&str> {
    out.files[i].lines().collect()
}

/// Two tools with one number would share a tool change, a file and a length
/// (#167): refused in every style, before a line is written.
#[test]
fn two_tools_with_one_number_are_refused_in_every_style() {
    for style in Style::ALL {
        let mut j = job(vec![
            toolpath("Bore", 7, pocket()),
            toolpath("Drill", 7, pocket()),
        ]);
        j.machine.tool_change = style;
        j.setups[0].toolpaths[1].tool.name = "5 mm drill".into();
        j.setups[0].toolpaths[1].tool.diameter = 5.0;
        let e = post(&j, &builtin("fluut/linuxcnc", "")).unwrap_err();
        let EmitError::ToolNumber(t) = &e else {
            panic!("{style:?}: {e:?}")
        };
        assert_eq!(t.number, 7);
        let e = e.to_string();
        for part in [
            "T7",
            "\"flat 7\"",
            "\"5 mm drill\"",
            "\"Bore\"",
            "\"Drill\"",
        ] {
            assert!(e.contains(part), "{part} in {e}");
        }
        // The same tool twice is one tool.
        j.setups[0].toolpaths[1].tool = j.setups[0].toolpaths[0].tool.clone();
        post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
        // A manual NC item has no tool of its own.
        let stop = one_pass(vec![Segment::Marker {
            kind: MarkerKind::Stop,
        }]);
        let mut item = toolpath("Stop", 7, stop);
        item.tool = ToolInfo {
            number: 7,
            ..ToolInfo::default()
        };
        j.setups[0].toolpaths.insert(1, item);
        post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    }
}

/// The lines of `l` from the one equal to `from`, `n` of them.
fn from_line<'a>(l: &[&'a str], from: &str, n: usize) -> Vec<&'a str> {
    let i = l
        .iter()
        .position(|x| *x == from)
        .unwrap_or_else(|| panic!("{from} not in {l:#?}"));
    l[i..(i + n).min(l.len())].to_vec()
}

#[test]
fn one_file_per_tool_splits_at_each_tool() {
    let out = post(&styled(Style::OneFilePerTool), &builtin("fluut/gcode", "")).unwrap();
    assert_eq!(out.files.len(), 2);
    let a = file_lines(&out, 0);
    let b = file_lines(&out, 1);
    for l in [&a, &b] {
        assert!(!l.iter().any(|x| x.contains("M6")), "{l:#?}");
        assert!(l[0].starts_with("(FluutCAM"), "{l:#?}");
        assert_eq!(*l.last().unwrap(), "M30");
        assert!(l.contains(&"G21"), "each file has the header");
    }
    // Each file starts with its tool and the tool it follows, after the
    // provenance comments.
    let start = |l: &[&str]| {
        let i = l.iter().position(|x| x.starts_with("(Tool ")).unwrap();
        assert!(l[..i].iter().all(|x| x.starts_with('(')), "{l:#?}");
        [l[i].to_owned(), l[i + 1].to_owned()]
    };
    assert_eq!(start(&a), ["(Tool 1 of 2: T1 flat 1)", "(First tool)"]);
    assert_eq!(
        start(&b),
        ["(Tool 2 of 2: T2 flat 2)", "(Follows T1: flat 1)"]
    );
    // Both toolpaths of tool 1 are in the first file.
    assert!(a.contains(&"(A)") && a.contains(&"(B)") && !a.contains(&"(C)"));
    assert!(b.contains(&"(C)"));
    // Each file is a program of its own, with its Setup's work offset.
    assert!(b.contains(&"(Top)"), "{b:#?}");
    // The spindle stops before the end of the first file and starts again
    // in the second.
    assert_eq!(from_line(&a, "M5", 2), ["M5", "M30"]);
    assert!(b.contains(&"S12000 M3"));
}

#[test]
fn one_file_per_tool_numbers_each_program_and_marks_a_size_split() {
    let o = "[options.o_number]\ntype = 'number'\ndefault = 0\nhelp = 'n'\nvalue = 100\n\
             [output]\nmax_file_size = 100";
    let out = post(&styled(Style::OneFilePerTool), &builtin("fluut/gcode", o)).unwrap();
    assert!(out.files.len() > 2, "split for size too: {:#?}", out.files);
    for (k, f) in out.files.iter().enumerate() {
        assert_eq!(f.lines().next().unwrap(), format!("O{}", 100 + k));
    }
    let same = out
        .files
        .iter()
        .filter(|f| f.contains("(Same tool as the file before)"))
        .count();
    assert_eq!(same, out.files.len() - 2, "{:#?}", out.files);
}

#[test]
fn a_pause_stops_the_spindle_retracts_parks_and_asks_for_the_tool() {
    let mut j = styled(Style::Pause);
    j.machine.z_top = Some(-2.0);
    let out = post(&j, &builtin("fluut/gcode", "")).unwrap();
    assert_eq!(out.files.len(), 1);
    assert!(other_warnings(&out).is_empty(), "{:?}", out.warnings);
    let l = lines(&out);
    assert!(!l.iter().any(|x| x.contains("M6")), "{l:#?}");
    // The first tool is named, without a stop.
    assert!(l.contains(&"(Tool T1: flat 1)"));
    assert_eq!(l.iter().filter(|x| x.starts_with("M0")).count(), 2);
    assert_eq!(
        from_line(&l, "M5", 7),
        [
            "M5",
            "G53 G0 Z-2",
            "G91 G30 X0 Y0",
            "G90",
            "M0 (Change to T2: flat 2)",
            "M0 (Set Z zero for T2 in G54: flat 2)",
            "S12000 M3",
        ]
    );
    // After the pause the tool goes up before it goes across (#170), and
    // every axis is written again.
    assert_eq!(
        from_line(&l, "(C)", 4),
        ["(C)", "G53 G0 Z-2", "G0 X0 Y0", "G0 Z10"]
    );
}

#[test]
fn a_pause_without_a_re_probe_applies_the_stored_length() {
    let mut j = styled(Style::Pause);
    j.machine.reprobe_z = false;
    let l = post(&j, &builtin("fluut/linuxcnc", "")).unwrap().files[0].clone();
    let l: Vec<&str> = l.lines().collect();
    assert_eq!(
        from_line(&l, "M0 (Change to T2: flat 2)", 2),
        ["M0 (Change to T2: flat 2)", "G43 H2"]
    );
    assert!(!l.iter().any(|x| x.contains("Set Z zero")));
    // grbl has no tool table: nothing applies a length.
    let out = post(&j, &builtin("fluut/grbl", "")).unwrap();
    let l = lines(&out);
    assert!(
        !l.iter()
            .any(|x| x.contains("G43") || x.contains("Set Z zero"))
    );
    // With a re-probe, LinuxCNC writes no G43: the new zero is the length.
    j.machine.reprobe_z = true;
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    let l = lines(&out);
    assert!(!l.iter().any(|x| x.starts_with("G43")), "{l:#?}");
    assert!(l.contains(&"M0 (Set Z zero for T2 in G54: flat 2)"));
}

#[test]
fn a_pause_always_re_probes_without_a_length_offset() {
    let mut j = styled(Style::Pause);
    j.machine.reprobe_z = false;
    // Masso-, Marlin- or RepRapFirmware-like: no length offset, so no M6
    // with a tool table.
    let none = "[tool_length]\nmethod = 'none'\n\
                [tool_change]\nstyles = ['one_file_per_tool', 'pause']";
    let out = post(&j, &builtin("fluut/gcode", none)).unwrap();
    assert!(lines(&out).contains(&"M0 (Set Z zero for T2 in G54: flat 2)"));
}

#[test]
fn a_pause_parks_as_the_controller_reads_g28_g30_and_g53() {
    let park = |extra: &str| {
        let out = post(&styled(Style::Pause), &builtin("fluut/gcode", extra)).unwrap();
        let l = lines(&out);
        let j = l.iter().position(|x| x.starts_with("M0 (Change")).unwrap();
        let i = l[..j]
            .iter()
            .rposition(|x| x.starts_with("G53 G0 Z"))
            .unwrap();
        (
            l[i + 1..j]
                .iter()
                .map(|x| x.to_string())
                .collect::<Vec<_>>(),
            other_warnings(&out)
                .into_iter()
                .cloned()
                .collect::<Vec<_>>(),
        )
    };
    assert_eq!(park("[park]\nmethod = 'g28'").0, ["G91 G28 X0 Y0", "G90"]);
    // G28 homes on RepRapFirmware and Marlin.
    assert_eq!(
        park("[park]\nmethod = 'g28'\ng28 = 'homing'").0,
        ["G28 X Y"]
    );
    assert_eq!(
        park("[park]\nmethod = 'g53'\nposition = [10, -20.5]").0,
        ["G53 G0 X10 Y-20.5"]
    );
    let (lines, w) = park("[park]\nmethod = 'none'");
    assert!(lines.is_empty(), "{lines:?}");
    assert_eq!(w.len(), 1);
    assert_eq!(w[0].kind, WarningKind::ParksDropped);
    assert_eq!(w[0].summary(), "parks left out: 1 park in 1 toolpath");
    assert!(w[0].details()[0].starts_with("Setup \"Top\", toolpath \"C\""));
}

#[test]
fn without_g53_the_retract_goes_to_the_safe_z_in_work_coordinates() {
    let out = post(
        &styled(Style::Pause),
        &builtin("fluut/gcode", "[machine_moves]\ng53 = false"),
    )
    .unwrap();
    let l = lines(&out);
    assert_eq!(from_line(&l, "M5", 2), ["M5", "G0 Z5"]);
    let w = other_warnings(&out);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].kind, WarningKind::RetractsInWorkCoordinates);
    assert_eq!(
        w[0].summary(),
        "safe retracts in work coordinates: 1 retract in 1 toolpath"
    );
}

#[test]
fn m6_with_a_tool_table_applies_the_stored_length() {
    let out = post(&styled(Style::M6ToolTable), &builtin("fluut/linuxcnc", "")).unwrap();
    let l = lines(&out);
    assert_eq!(from_line(&l, "T2 M6", 2), ["T2 M6", "G43 H2"]);
    // Masso: no G43, M6 applies the stored length; a second tool is fine.
    let masso = "[tool_length]\nmethod = 'none'\nm6_applies_length = true";
    let out = post(&styled(Style::M6ToolTable), &builtin("fluut/gcode", masso)).unwrap();
    let l = lines(&out);
    assert!(l.contains(&"T2 M6"));
    assert!(!l.iter().any(|x| x.starts_with("G43")));
}

#[test]
fn m6_with_a_touch_off_writes_g43_only_where_the_controller_needs_it() {
    let j = styled(Style::M6TouchOff);
    // LinuxCNC keeps the touch off in its tool table: G43 applies it.
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert_eq!(from_line(&lines(&out), "T2 M6", 2), ["T2 M6", "G43 H2"]);
    // A controller that sets the touch off directly gets no G43.
    let out = post(
        &j,
        &builtin("fluut/linuxcnc", "[tool_length]\ntouch_off_g43 = false"),
    )
    .unwrap();
    let l = lines(&out);
    assert!(l.contains(&"T2 M6"));
    assert!(!l.iter().any(|x| x.starts_with("G43")), "{l:#?}");
}

#[test]
fn a_style_the_post_cannot_write_is_refused() {
    let e = post(&styled(Style::M6ToolTable), &builtin("fluut/grbl", "")).unwrap_err();
    let EmitError::Refused {
        setup,
        toolpath,
        capability,
        what,
    } = &e
    else {
        panic!("{e:?}");
    };
    assert_eq!((setup.as_str(), toolpath.as_deref()), ("Top", Some("A")));
    assert_eq!(*capability, Capability::ToolChange);
    assert!(what.contains("\"m6_tool_table\""), "{what}");
    assert!(what.contains("one_file_per_tool, pause"), "{what}");
}

#[test]
fn conditions_see_the_tool_change_style() {
    let c = compiled(
        "[blocks.header]\nmode = 'append'\n\
         lines = [{ when = \"machine.tool_change == 'one_file_per_tool'\", line = '(ONE)' }, \
                  { when = \"machine.tool_change == 'm6_tool_table'\", line = '(TABLE)' }]",
    );
    let j = job(vec![toolpath("A", 1, pocket())]);
    assert!(lines(&post(&j, &c).unwrap()).contains(&"(TABLE)"));
    let mut j = j;
    j.machine.tool_change = Style::OneFilePerTool;
    assert!(lines(&post(&j, &c).unwrap()).contains(&"(ONE)"));
}

#[test]
fn a_machine_with_no_settings_makes_one_file_per_tool() {
    // #95: there is no "no machine"; a machine file that says nothing about
    // tool changes makes the choice every controller can run.
    assert_eq!(MachineInfo::default().tool_change, Style::OneFilePerTool);
    let mut j = styled(Style::M6ToolTable);
    j.machine = MachineInfo::default();
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert_eq!(out.files.len(), 2);
}

fn plate() -> fluut_model::machine::TouchPlate {
    fluut_model::machine::TouchPlate {
        position: [10.0, 20.0],
        thickness: 15.0,
        probe_feed: 50.0,
        max_depth: 40.0,
    }
}

#[test]
fn a_touch_plate_re_probes_with_a_probing_cycle() {
    let mut j = styled(Style::Pause);
    j.machine.touch_plate = Some(plate());
    for id in ["fluut/linuxcnc", "fluut/grbl"] {
        let out = post(&j, &builtin(id, "")).unwrap();
        assert!(other_warnings(&out).is_empty(), "{id}: {:?}", out.warnings);
        let l = lines(&out);
        assert!(!l.iter().any(|x| x.contains("Set Z zero")), "{id}: {l:#?}");
        assert_eq!(
            from_line(&l, "M0 (Change to T2: flat 2)", 7),
            [
                "M0 (Change to T2: flat 2)",
                // Up again: the operator may have moved the tool (#170).
                "G53 G0 Z0",
                "G0 X10 Y20",
                "G91 G38.2 Z-40 F50",
                "G90",
                "G10 L20 P0 Z15",
                "G0 Z5",
            ],
            "{id}"
        );
        // After the cycle every axis is written again.
        assert_eq!(
            from_line(&l, "(C)", 4),
            ["(C)", "G53 G0 Z0", "G0 X0 Y0", "G0 Z10"],
            "{id}"
        );
    }
    // In inches, the plate's values are converted.
    let out = post(&j, &builtin("fluut/linuxcnc", "[output]\nunits = 'inch'")).unwrap();
    let l = lines(&out);
    assert!(l.contains(&"G91 G38.2 Z-1.5748 F1.9685"), "{l:#?}");
    assert!(l.contains(&"G10 L20 P0 Z0.5906"), "{l:#?}");
}

#[test]
fn without_a_probing_cycle_the_touch_plate_re_probe_is_a_stop_with_a_warning() {
    let mut j = styled(Style::Pause);
    j.machine.touch_plate = Some(plate());
    let out = post(&j, &builtin("fluut/gcode", "")).unwrap();
    let l = lines(&out);
    assert!(
        l.contains(&"M0 (Set Z zero for T2 in G54: flat 2)"),
        "{l:#?}"
    );
    assert!(!l.iter().any(|x| x.contains("G38.2")), "{l:#?}");
    let w = other_warnings(&out);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].kind, WarningKind::ProbesAsPrompts);
    assert!(w[0].details()[0].contains("probe.g38_2"), "{:?}", w[0]);
    // Without the re-probe the plate is not used.
    j.machine.reprobe_z = false;
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert!(!out.files[0].contains("G38.2"));
}

#[test]
fn a_machine_can_park_at_the_end_of_each_program() {
    let mut j = styled(Style::M6ToolTable);
    j.machine.z_top = Some(0.0);
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert!(!out.files[0].contains("G30"), "off by default");
    j.machine.park_at_end = true;
    j.machine.homed = true;
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert!(other_warnings(&out).is_empty(), "{:?}", out.warnings);
    let l = lines(&out);
    let end = l.iter().rposition(|x| *x == "M5").unwrap();
    assert_eq!(
        &l[end..],
        ["M5", "G53 G0 Z0", "G91 G30 X0 Y0", "G90", "M30"]
    );
    // One file per tool parks at the end of each file.
    j.machine.tool_change = Style::OneFilePerTool;
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert_eq!(out.files.len(), 2);
    for f in &out.files {
        let l: Vec<&str> = f.lines().collect();
        let end = l.iter().rposition(|x| *x == "M5").unwrap();
        assert_eq!(
            &l[end..],
            ["M5", "G53 G0 Z0", "G91 G30 X0 Y0", "G90", "M30"]
        );
    }
    // The same warnings as a pause where the post cannot retract or park.
    let out = post(
        &j,
        &builtin(
            "fluut/linuxcnc",
            "[machine_moves]\ng53 = false\n[park]\nmethod = 'none'",
        ),
    )
    .unwrap();
    let kinds: Vec<WarningKind> = out.warnings.iter().map(|w| w.kind).collect();
    assert_eq!(
        kinds,
        [
            WarningKind::RetractsInWorkCoordinates,
            WarningKind::ParksDropped
        ]
    );
    assert!(out.warnings[1].details()[0].contains("end of the program"));
}

fn dialect_error(e: &EmitError) -> &DialectError {
    match e {
        EmitError::Dialect(d) => d,
        _ => panic!("{e:?}"),
    }
}

fn at(setup: Option<&str>, toolpath: Option<&str>, line: usize, text: &str) -> DialectLine {
    DialectLine {
        setup: setup.map(str::to_owned),
        toolpath: toolpath.map(str::to_owned),
        file: 0,
        line,
        text: text.to_owned(),
    }
}

/// The dialect check (#87): a template that writes a code the post's
/// declarations do not accept stops posting, naming the Setup, the
/// toolpath, the code and the line.
#[test]
fn a_code_the_declarations_forbid_stops_posting() {
    // The test post has no canned cycles: G81 is not declared.
    let c = compiled("[blocks.toolpath_start]\nlines = ['([TOOLPATH_NAME])', 'G81 X0 Y0 Z-1 R1']");
    let e = post(&job(vec![toolpath("Holes", 1, pocket())]), &c).unwrap_err();
    let d = dialect_error(&e);
    assert_eq!(d.groups.len(), 1);
    let g = &d.groups[0];
    assert!(g.why.contains("blocks.cycle_drill"), "{}", g.why);
    assert_eq!(g.count, 1);
    assert_eq!(
        g.lines,
        [at(Some("Top"), Some("Holes"), 8, "G81 X0 Y0 Z-1 R1")]
    );
    assert_eq!(g.summary(), format!("{} (1 line)", g.why));
    assert_eq!(
        g.details(),
        ["Setup \"Top\", toolpath \"Holes\": line 8: G81 X0 Y0 Z-1 R1"]
    );
    assert_eq!(
        e.to_string(),
        format!(
            "cannot post: {} (1 line)\n  Setup \"Top\", toolpath \"Holes\": line 8: G81 X0 Y0 Z-1 R1",
            g.why
        )
    );
}

/// A line of the program's own (the header) and a Setup's line (its
/// `setup_start` block) are named by where they are.
#[test]
fn a_fault_outside_a_toolpath_names_the_program_or_the_setup() {
    let c = compiled("[blocks.header]\nlines = ['G21 G90 G64']");
    let e = post(&job(vec![toolpath("A", 1, pocket())]), &c).unwrap_err();
    let g = &dialect_error(&e).groups[0];
    assert_eq!(
        g.why,
        "the post does not declare that path control (path_control.codes), so the \
         controller does not accept G64"
    );
    assert_eq!(g.details(), ["The program: line 3: G21 G90 G64"]);
    // Grbl has no G64 (D18).
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.machine.tool_change = Style::OneFilePerTool;
    let c = builtin(
        "fluut/grbl",
        "[blocks.setup_start]
lines = ['[WORK_OFFSET] G64']",
    );
    let e = post(&j, &c).unwrap_err();
    let g = &dialect_error(&e).groups[0];
    assert!(g.why.contains("G64"), "{}", g.why);
    assert_eq!(g.lines[0].setup.as_deref(), Some("Top"));
    assert_eq!(g.lines[0].toolpath, None);
    assert!(
        g.details()[0].starts_with("Setup \"Top\": line "),
        "{:?}",
        g.details()
    );
}

/// Text a user puts in a manual NC item is checked like any other line.
#[test]
fn user_text_passed_through_is_checked() {
    let c = compiled(
        "[blocks.manual_nc]\nlines = [{ when = \"marker.kind == 'pass_through'\", line = '[COMMENT]' }]",
    );
    let mut tps = vec![toolpath("A", 1, pocket())];
    tps.push(ToolpathJob {
        name: "Macro".into(),
        result: Arc::new(
            ToolpathResult::new(vec![Pass::new(
                PassKind::Cut,
                vec![Segment::Marker {
                    kind: MarkerKind::PassThrough("M98 P100".into()),
                }],
            )])
            .unwrap(),
        ),
        ..toolpath("Macro", 1, pocket())
    });
    let e = post(&job(tps), &c).unwrap_err();
    let g = &dialect_error(&e).groups[0];
    assert!(
        g.why.starts_with("the controller does not accept M98"),
        "{}",
        g.why
    );
    assert!(
        g.details()[0].starts_with("Setup \"Top\", toolpath \"Macro\": line "),
        "{:?}",
        g.details()
    );
}

/// Every line the check rejects is reported, not only the first: one group
/// per reason in the order each first happened, with its lines, at most
/// ten listed and the rest counted.
#[test]
fn every_rejected_line_is_reported_by_reason() {
    let c = compiled(
        "[blocks.header]\nlines = ['G21 G90 G64']\n\
         [blocks.toolpath_start]\nlines = ['G81 X0 Y0 Z-1 R1', 'G64']",
    );
    let names: Vec<String> = (1..=12).map(|i| format!("T{i}")).collect();
    let tps = names.iter().map(|n| toolpath(n, 1, pocket())).collect();
    let e = post(&job(tps), &c).unwrap_err();
    let d = dialect_error(&e);
    let whys: Vec<&str> = d.groups.iter().map(|g| g.why.as_str()).collect();
    assert_eq!(whys.len(), 2, "{whys:?}");
    assert!(whys[0].contains("G64"), "{whys:?}");
    assert!(whys[1].contains("blocks.cycle_drill"), "{whys:?}");
    // G64: the header and each toolpath.
    assert_eq!(d.groups[0].count, 13);
    assert_eq!(d.groups[0].lines.len(), 10);
    assert_eq!(d.groups[0].lines[0].text, "G21 G90 G64");
    assert_eq!(d.groups[0].lines[1].toolpath.as_deref(), Some("T1"));
    assert_eq!(d.groups[0].summary(), format!("{} (13 lines)", whys[0]));
    let details = d.groups[0].details();
    assert_eq!(details.len(), 11);
    assert_eq!(details[10], "and 3 more lines");
    assert_eq!(d.groups[1].count, 12);
    assert_eq!(d.groups[1].details()[10], "and 2 more lines");
    assert_eq!(d.line_count(), 25);
}

/// A capability the post refuses still stops posting by itself: the lines
/// after it are not written, so their check would be incomplete.
#[test]
fn a_refusal_comes_before_rejected_lines() {
    let e = post(
        &styled(Style::M6ToolTable),
        &builtin(
            "fluut/grbl",
            "[blocks.header]\nmode = 'append'\nlines = ['G64']",
        ),
    )
    .unwrap_err();
    assert!(matches!(e, EmitError::Refused { .. }), "{e:?}");
}

#[test]
fn a_line_after_the_first_file_names_its_file() {
    assert_eq!(super::line_ref(0, 14), "14");
    assert_eq!(super::line_ref(1, 14), "14 of file 2");
}

/// A Setup's work offset the post cannot write stops posting before any
/// line is written, naming the Setup and the offsets the post offers (#82).
#[test]
fn a_work_offset_the_post_cannot_write_is_refused() {
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.setups[0].work_offset = "G59.1".into();
    j.machine.tool_change = Style::OneFilePerTool;
    let e = post(&j, &builtin("fluut/grbl", "")).unwrap_err();
    let EmitError::Refused {
        setup,
        toolpath,
        capability,
        what,
    } = &e
    else {
        panic!("{e:?}");
    };
    assert_eq!((setup.as_str(), toolpath.as_deref()), ("Top", None));
    assert_eq!(*capability, Capability::WorkOffsets);
    assert_eq!(
        what,
        "the work offset \"G59.1\" is not one this post can write (it offers: G54, G55, G56, \
         G57, G58, G59); choose one of them for the Setup"
    );
    assert!(
        e.to_string()
            .starts_with("Setup \"Top\": cannot post: the work offset"),
        "{e}"
    );
    // LinuxCNC has G59.1 (D18).
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert!(lines(&out).contains(&"G59.1"));
}

/// The offset is written in the post's own form, and numbered forms are
/// accepted by the dialect check because the post declares them.
#[test]
fn a_work_offset_is_written_in_the_posts_form() {
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.machine.tool_change = Style::OneFilePerTool;
    j.setups[0].work_offset = "g055".into();
    let out = post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
    assert!(lines(&out).contains(&"G55"), "{:#?}", lines(&out));
    let extended = "[work_offsets]\nnumbered = [{ prefix = 'G54.1 P', first = 1, last = 500 }]";
    j.setups[0].work_offset = "G54.1P7".into();
    let out = post(&j, &builtin("fluut/linuxcnc", extended)).unwrap();
    assert!(lines(&out).contains(&"G54.1 P7"), "{:#?}", lines(&out));
    // Without the declaration the same offset is refused.
    let e = post(&j, &builtin("fluut/linuxcnc", "")).unwrap_err();
    assert!(matches!(
        e,
        EmitError::Refused {
            capability: Capability::WorkOffsets,
            ..
        }
    ));
    // A letter form such as Centroid's E1 to E18.
    let e_form = "[work_offsets]\nnumbered = [{ prefix = 'E', first = 1, last = 18 }]\n\
                  [dialect]\nadd_words = ['E']";
    j.setups[0].work_offset = "E18".into();
    let out = post(&j, &builtin("fluut/linuxcnc", e_form)).unwrap();
    assert!(lines(&out).contains(&"E18"), "{:#?}", lines(&out));
}

/// A Setup with no offset given posts in G54, the controller's default.
#[test]
fn a_setup_job_defaults_to_g54() {
    assert_eq!(SetupJob::default().work_offset, "G54");
}

// ------------------------------------------------- controller codes (#83)

/// `manual_nc` lines for every marker kind, and a dwell block in
/// milliseconds.
const NC_MS: &str = "[blocks.manual_nc]\nlines = [\
    {when = \"marker.kind == 'stop'\", line = 'M0'}, \
    {when = \"marker.kind == 'optional_stop'\", line = 'M1'}, \
    {when = \"marker.kind == 'dwell'\", line = 'G4 P[DWELL_MS]'}]\n\
    [blocks.dwell]\nlines = ['G4 P[DWELL_MS]']";

fn kinds(w: &[PostWarning]) -> Vec<WarningKind> {
    w.iter().map(|w| w.kind).collect()
}

/// Dwells are seconds inside FluutCAM; a post writes `[DWELL]` (seconds)
/// or `[DWELL_MS]` (milliseconds), and a dwell outside the controller's
/// range is written at the limit, with a warning.
#[test]
fn dwells_in_milliseconds_within_the_controller_range() {
    let m = |kind| Segment::Marker { kind };
    let r = one_pass(vec![
        m(MarkerKind::Dwell(1.5)),
        m(MarkerKind::Dwell(500.0)),
        m(MarkerKind::Dwell(0.001)),
    ]);
    let l = all_lines(&[NC_MS], r.clone());
    assert!(l.iter().any(|x| x == "G4 P1500"), "{l:?}");
    assert!(l.iter().any(|x| x == "G4 P500000"), "{l:?}");
    let range = "[dwell]\nmin = 0.01\nmax = 327.67";
    let out = post(
        &job(vec![toolpath("Waits", 1, r)]),
        &compiled_stack(&[NC_MS, range]),
    )
    .unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "G4 P1500").unwrap();
    assert_eq!(&l[i..i + 3], ["G4 P1500", "G4 P327670", "G4 P10"]);
    assert_eq!(kinds(&out.warnings), [WarningKind::DwellsClamped]);
    assert_eq!(
        out.warnings[0].summary(),
        "dwells clamped: 2 dwells in 1 toolpath"
    );
    assert_eq!(
        out.warnings[0].details(),
        [
            "Setup \"Top\", toolpath \"Waits\": 1 dwell; the controller's longest dwell is \
             327.67 s (dwell.max), so the dwell is shorter than asked",
            "Setup \"Top\", toolpath \"Waits\": 1 dwell; the controller's shortest dwell is \
             0.01 s (dwell.min), so the dwell is longer than asked",
        ]
    );
}

/// A canned cycle's dwell is clamped too, and comes in milliseconds as
/// `[CYCLE_P_MS]`.
#[test]
fn cycle_dwells_come_in_both_units_and_are_clamped() {
    let spot = "[blocks.cycle_spot]\nlines = ['[CYCLE_RETURN] G82 [X] [Y] Z[CYCLE_Z] R[CYCLE_R] P[CYCLE_P_MS] Q[CYCLE_P]']\n\
        [blocks.cycle_point]\nlines = ['[X] [Y]']\n[blocks.cycle_end]\nlines = ['G80']\n\
        [dwell]\nmax = 0.25";
    let mut r = (*holes(CycleKind::Spot, None)).clone();
    let segs = r.passes()[0]
        .segments
        .iter()
        .map(|s| match s {
            Segment::Cycle { at, cycle, m } => Segment::Cycle {
                at: *at,
                cycle: CycleParams {
                    dwell_s: Some(0.5),
                    ..*cycle
                },
                m: *m,
            },
            s => s.clone(),
        })
        .collect();
    r = ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap();
    let out = post(
        &job(vec![toolpath("Spot", 1, Arc::new(r))]),
        &compiled(spot),
    )
    .unwrap();
    assert!(
        lines(&out)
            .iter()
            .any(|l| l.starts_with("G99 G82") && l.contains("P250 Q0.25")),
        "{:?}",
        lines(&out)
    );
    assert_eq!(kinds(&out.warnings), [WarningKind::DwellsClamped]);
}

/// A speed outside the controller's spindle range is written at the
/// limit, with a warning; 0 is no limit.
#[test]
fn spindle_speeds_outside_the_controller_range_are_clamped() {
    let w = warnings_of(&[""], vec![toolpath("A", 1, pocket())]);
    assert!(w.is_empty());
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[spindle]\nmax_rpm = 10000"),
    )
    .unwrap();
    assert!(lines(&out).contains(&"M3 S10000"), "{:?}", lines(&out));
    assert_eq!(kinds(&out.warnings), [WarningKind::SpindleSpeedsClamped]);
    assert_eq!(
        out.warnings[0].summary(),
        "spindle speeds clamped: 1 speed in 1 toolpath"
    );
    assert!(
        out.warnings[0].details()[0]
            .ends_with("the controller's highest spindle speed is 10000 rev/min (spindle.max_rpm)"),
        "{:?}",
        out.warnings[0].details()
    );
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[spindle]\nmin_rpm = 15000"),
    )
    .unwrap();
    assert!(lines(&out).contains(&"M3 S15000"), "{:?}", lines(&out));
}

/// The start delay is a dwell after each spindle start; without a dwell
/// block it is left out, with a warning.
#[test]
fn the_spindle_start_delay_is_a_dwell_after_the_spindle_starts() {
    let delay = "[options.spindle_start_delay]\ntype = 'number'\ndefault = 0\nmin = 0\n\
        help = 'Seconds.'\nvalue = 2.5";
    let l = all_lines(
        &["[blocks.dwell]\nlines = ['G4 P[DWELL]']", delay],
        pocket(),
    );
    let i = l.iter().position(|x| x == "M3 S12000").unwrap();
    assert_eq!(l[i + 1], "G4 P2.5");
    // A delay of 0 writes none.
    let l = all_lines(&["[blocks.dwell]\nlines = ['G4 P[DWELL]']"], pocket());
    assert!(!l.iter().any(|x| x.starts_with("G4")), "{l:?}");
    let w = warnings_of(&[delay], vec![toolpath("A", 1, pocket())]);
    assert_eq!(kinds(&w), [WarningKind::DwellsDropped]);
    assert!(
        w[0].details()[0].ends_with("so the spindle start delay is left out"),
        "{:?}",
        w[0].details()
    );
}

/// A spindle the program cannot switch: the post's prompt asks the
/// operator, or the start and stop are left out with a warning.
#[test]
fn a_spindle_the_controller_does_not_switch_is_a_prompt_or_left_out() {
    let manual = "[spindle]\ncontrolled = false";
    let prompt = "[blocks.spindle_prompt]\nlines = [\
        {when = 'state.spindle_on', line = 'M0 (Start the spindle: [S] rev/min)'}, \
        {when = '!state.spindle_on', line = 'M0 (Stop the spindle)'}]";
    let l = all_lines(&[manual, prompt], pocket());
    assert!(
        !l.iter().any(|x| x.starts_with("M3 ") || x == "M5"),
        "{l:?}"
    );
    let start = l
        .iter()
        .position(|x| x == "M0 (Start the spindle: 12000 rev/min)");
    let stop = l.iter().position(|x| x == "M0 (Stop the spindle)");
    assert!(start.is_some() && stop > start, "{l:?}");
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &compiled(manual)).unwrap();
    assert!(
        !lines(&out).iter().any(|x| x.starts_with("M3 ")),
        "{:?}",
        lines(&out)
    );
    assert_eq!(kinds(&out.warnings), [WarningKind::SpindleCodesDropped]);
    assert_eq!(
        out.warnings[0].summary(),
        "spindle starts and stops left out: 2 starts and stops in 1 toolpath"
    );
    // A post without spindle codes also warns.
    let w = warnings_of(
        &["[blocks.spindle_on]\nmode = 'remove'\n[blocks.spindle_off]\nmode = 'remove'"],
        vec![toolpath("A", 1, pocket())],
    );
    assert_eq!(kinds(&w), [WarningKind::SpindleCodesDropped]);
    assert_eq!(w[0].count, 2);
}

/// Coolant the controller cannot switch is left out, with a warning; the
/// code of each kind is the post's.
#[test]
fn coolant_the_controller_cannot_switch_is_left_out() {
    let codes = "[blocks.coolant_on]\nlines = [\
        {when = \"state.coolant == 'mist'\", line = 'M7'}, \
        {when = \"state.coolant == 'flood'\", line = 'M8'}]\n\
        [blocks.coolant_off]\nlines = ['M9']";
    let with = |c| {
        let mut t = toolpath("A", 1, pocket());
        t.coolant = c;
        vec![t]
    };
    let out = post(&job(with(Coolant::Mist)), &compiled(codes)).unwrap();
    assert!(lines(&out).contains(&"M7"));
    assert!(out.warnings.is_empty());
    let flood_only = "[coolant]\nkinds = ['flood']";
    let out = post(
        &job(with(Coolant::Mist)),
        &compiled_stack(&[codes, flood_only]),
    )
    .unwrap();
    assert!(
        !lines(&out).iter().any(|x| *x == "M7" || *x == "M9"),
        "{:?}",
        lines(&out)
    );
    assert_eq!(kinds(&out.warnings), [WarningKind::CoolantDropped]);
    assert_eq!(
        out.warnings[0].summary(),
        "coolant left out: 1 time in 1 toolpath"
    );
    assert!(
        out.warnings[0].details()[0]
            .ends_with("the controller has no mist coolant (coolant.kinds)")
    );
    let out = post(
        &job(with(Coolant::Flood)),
        &compiled_stack(&[codes, flood_only]),
    )
    .unwrap();
    assert!(lines(&out).contains(&"M8") && out.warnings.is_empty());
    // A post without a coolant_on block says so.
    let w = warnings_of(&[""], with(Coolant::Flood));
    assert_eq!(kinds(&w), [WarningKind::CoolantDropped]);
    assert!(w[0].details()[0].ends_with("the post has no `coolant_on` block"));
}

/// An optional stop is M1 where the controller has one; else a stop or
/// nothing, as the post says, with a warning.
#[test]
fn optional_stops_follow_the_controller() {
    let r = one_pass(vec![Segment::Marker {
        kind: MarkerKind::OptionalStop,
    }]);
    let l = all_lines(&[NC_MS], r.clone());
    assert!(l.iter().any(|x| x == "M1"), "{l:?}");
    let out = post(
        &job(vec![toolpath("A", 1, r.clone())]),
        &compiled_stack(&[NC_MS, "[optional_stop]\nmethod = 'stop'"]),
    )
    .unwrap();
    assert!(lines(&out).contains(&"M0") && !lines(&out).contains(&"M1"));
    assert_eq!(kinds(&out.warnings), [WarningKind::OptionalStopsAsStops]);
    assert_eq!(
        out.warnings[0].summary(),
        "optional stops written as stops: 1 stop in 1 toolpath"
    );
    let out = post(
        &job(vec![toolpath("A", 1, r)]),
        &compiled_stack(&[NC_MS, "[optional_stop]\nmethod = 'drop'"]),
    )
    .unwrap();
    assert!(!lines(&out).iter().any(|x| *x == "M0" || *x == "M1"));
    assert_eq!(kinds(&out.warnings), [WarningKind::OptionalStopsDropped]);
}

/// A stop that stops the spindle too (Mach4's M0 and M1) is followed by a
/// spindle start, with its delay: else the next cut has a spindle at rest.
/// Not while the spindle is off, and not after other manual NC items.
#[test]
fn the_spindle_starts_again_after_a_stop_that_stops_it() {
    let marks = |kind: MarkerKind| {
        let mut segs = pocket().segments().cloned().collect::<Vec<_>>();
        segs.insert(1, Segment::Marker { kind });
        one_pass(segs)
    };
    let again = "[spindle]\nrestart_after_stop = true";
    let delay = "[options.spindle_start_delay]\ntype = 'number'\ndefault = 0\nmin = 0\n\
        help = 'Seconds.'\nvalue = 2.5\n[blocks.dwell]\nlines = ['G4 P[DWELL]']";
    for (kind, code) in [(MarkerKind::Stop, "M0"), (MarkerKind::OptionalStop, "M1")] {
        let l = all_lines(&[NC_MS, again, delay], marks(kind.clone()));
        let i = l.iter().position(|x| x == code).unwrap();
        assert_eq!(l[i + 1..i + 3], ["M3 S12000", "G4 P2.5"], "{l:?}");
        // Unless the post says so, a stop leaves the spindle as it is.
        let l = all_lines(&[NC_MS, delay], marks(kind.clone()));
        assert_eq!(l.iter().filter(|x| x.starts_with("M3 ")).count(), 1);
        // A toolpath of stops alone, before the spindle has started.
        let only = one_pass(vec![Segment::Marker { kind }]);
        let l = all_lines(&[NC_MS, again, delay], only);
        assert!(!l.iter().any(|x| x.starts_with("M3 ")), "{l:?}");
    }
    let l = all_lines(&[NC_MS, again], marks(MarkerKind::Dwell(1.0)));
    assert_eq!(l.iter().filter(|x| x.starts_with("M3 ")).count(), 1);
}

/// After such a stop the spindle starts again only for what may cut: not
/// where the program switches it off next, and once for stops in a row. A
/// comment does not wait for it; a dwell, a code the user typed and the next
/// toolpath do.
#[test]
fn the_spindle_does_not_start_again_only_to_stop() {
    let again = "[spindle]\nrestart_after_stop = true\n[blocks.manual_nc]\nlines = [\
        {when = \"marker.kind == 'stop'\", line = 'M0'}, \
        {when = \"marker.kind == 'comment'\", line = '([COMMENT])'}, \
        {when = \"marker.kind == 'pass_through'\", line = '[COMMENT]'}, \
        {when = \"marker.kind == 'dwell'\", line = 'G4 P[DWELL_MS]'}]";
    let post_all = |tps: Vec<ToolpathJob>| -> Vec<String> {
        let out = post(&job(tps), &compiled(again)).unwrap();
        lines(&out).iter().map(|s| (*s).to_owned()).collect()
    };
    let ends_with = |kinds: &[MarkerKind]| {
        let mut segs = pocket().segments().cloned().collect::<Vec<_>>();
        segs.extend(kinds.iter().map(|k| Segment::Marker { kind: k.clone() }));
        one_pass(segs)
    };
    let starts = |l: &[String]| l.iter().filter(|x| x.starts_with("M3 ")).count();
    let stop = MarkerKind::Stop;
    // The end of the program, and a change of tool.
    let l = post_all(vec![toolpath(
        "A",
        1,
        ends_with(std::slice::from_ref(&stop)),
    )]);
    assert_eq!(starts(&l), 1, "{l:?}");
    let i = l.iter().position(|x| x == "M0").unwrap();
    assert_eq!(l[i + 1], "M5", "{l:?}");
    let l = post_all(vec![
        toolpath("A", 1, ends_with(std::slice::from_ref(&stop))),
        toolpath("B", 2, pocket()),
    ]);
    assert_eq!(starts(&l), 2, "{l:?}");
    let i = l.iter().position(|x| x == "M0").unwrap();
    assert_eq!(l[i + 1], "M5", "{l:?}");
    // The next toolpath has the same tool and speed: before its first move.
    let l = post_all(vec![
        toolpath("A", 1, ends_with(std::slice::from_ref(&stop))),
        toolpath("B", 1, pocket()),
    ]);
    assert_eq!(starts(&l), 2, "{l:?}");
    let i = l.iter().position(|x| x == "M0").unwrap();
    assert!(l[i + 1].starts_with("M3 "), "{l:?}");
    // Two stops and a comment, then a dwell or a typed code.
    for last in [
        MarkerKind::Dwell(1.0),
        MarkerKind::PassThrough("G1 X3 F100".into()),
    ] {
        let note = MarkerKind::Comment("look".into());
        let l = post_all(vec![toolpath(
            "A",
            1,
            ends_with(&[stop.clone(), stop.clone(), note, last]),
        )]);
        assert_eq!(starts(&l), 2, "{l:?}");
        let i = l.iter().position(|x| x == "M0").unwrap();
        assert_eq!(l[i + 1], "M0", "{l:?}");
        assert!(l[i + 2].contains("look"), "{l:?}");
        assert!(l[i + 3].starts_with("M3 "), "{l:?}");
    }
}

/// A feed above the controller's highest is written at it, with a warning
/// per move.
#[test]
fn feeds_above_the_controller_highest_are_clamped() {
    let out = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[feed]\nmax = 500"),
    )
    .unwrap();
    let l = lines(&out);
    assert!(
        l.contains(&"G1 Z-1 F300") && l.contains(&"G1 X10 F500"),
        "{l:?}"
    );
    assert_eq!(kinds(&out.warnings), [WarningKind::FeedsClamped]);
    assert_eq!(
        out.warnings[0].summary(),
        "feeds clamped: 2 moves in 1 toolpath"
    );
    assert!(
        out.warnings[0].details()[0]
            .ends_with("the controller's highest feed is 500 mm/min (feed.max)")
    );
}

// The program text form (#84).

#[test]
fn a_long_comment_is_shortened_or_left_out_with_a_warning() {
    let x = "[output]\nmax_line_length = 16\n[blocks.toolpath_start]\nlines = [\
             '([TOOLPATH_NAME])', 'G0 Z9 ([TOOLPATH_NAME])', 'G0 X10 Y20 Z9.5 ([TOOLPATH_NAME])']";
    let out = post(
        &job(vec![toolpath("A long toolpath name", 1, pocket())]),
        &compiled(x),
    )
    .unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| x.starts_with("(A long")).unwrap();
    assert_eq!(
        &l[i..i + 3],
        ["(A long toolpat)", "G0 Z9 (A long t)", "G0 X10 Y20 Z9.5"]
    );
    assert!(l.iter().all(|x| x.chars().count() <= 16), "{l:?}");
    let w = &out.warnings;
    assert_eq!(
        kinds(w),
        [WarningKind::CommentsShortened, WarningKind::CommentsDropped]
    );
    assert_eq!(
        w[0].summary(),
        "comments shortened: 2 comments in 1 toolpath"
    );
    assert_eq!(
        w[1].details(),
        [
            "Setup \"Top\", toolpath \"A long toolpath name\": 1 comment; the line is longer \
          than the 16 characters the controller reads (output.max_line_length)"
        ]
    );
}

/// The engine's own comments are wrapped, not shortened: nothing of the
/// provenance is lost, and no warning is given for it.
#[test]
fn the_engines_comments_are_wrapped_to_the_longest_line() {
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.provenance.hash = format!("sha256:{}", "ab".repeat(32));
    let out = post(&j, &compiled("[output]\nmax_line_length = 40")).unwrap();
    let l = lines(&out);
    let i = l.iter().position(|x| *x == "(Post hash:)").unwrap();
    // 38 characters of text a line; the hash is split inside.
    let hex = "ab".repeat(32);
    assert_eq!(l[i + 1], format!("(sha256:{})", &hex[..31]));
    assert_eq!(l[i + 2], format!("({})", &hex[31..]));
    assert!(l.iter().all(|x| x.chars().count() <= 40), "{l:?}");
    assert!(out.warnings.is_empty(), "{:?}", out.warnings);
}

#[test]
fn a_line_of_codes_longer_than_the_controller_reads_stops_the_post() {
    let e = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled("[output]\nmax_line_length = 11"),
    )
    .unwrap_err();
    let d = dialect_error(&e);
    assert_eq!(d.groups.len(), 1);
    let g = &d.groups[0];
    assert!(
        g.why.starts_with("a line is longer than the 11 characters"),
        "{}",
        g.why
    );
    // `G1 X10 F1000` is 12 characters.
    assert_eq!(g.count, 1);
    assert_eq!(g.lines[0].text, "G1 X10 F1000");
    assert_eq!(g.lines[0].toolpath.as_deref(), Some("A"));
}

#[test]
fn names_are_mapped_into_the_characters_the_controller_reads() {
    let mut t = toolpath("Fräser – 45° (rough)", 1, pocket());
    t.tool.name = "Ø6 flat".into();
    let out = post(
        &job(vec![t]),
        &compiled("[blocks.tool_change]\nlines = ['T[T] M6 ([TOOLNAME])']"),
    )
    .unwrap();
    let l = lines(&out);
    assert!(l.contains(&"(Fraser - 45deg [rough])"), "{l:?}");
    assert!(l.contains(&"T1 M6 (O6 flat)"), "{l:?}");
    let w = &out.warnings;
    assert_eq!(
        kinds(w),
        [
            WarningKind::CharactersReplaced,
            WarningKind::CommentTextReshaped
        ]
    );
    assert_eq!(
        w[0].summary(),
        "characters replaced: 2 names and notes in 1 toolpath"
    );
    assert!(
        w[0].details()[0].ends_with(
            "the controller reads only some characters (output.characters = \"ascii\"), so \
             the others are written with the nearest it reads"
        ),
        "{:?}",
        w[0].details()
    );
    assert_eq!(
        w[1].summary(),
        "parentheses in comments written as brackets: 1 name or note in 1 toolpath"
    );
}

#[test]
fn a_character_with_no_replacement_stops_the_post() {
    let e = post(&job(vec![toolpath("工具", 1, pocket())]), &compiled("")).unwrap_err();
    let g = &dialect_error(&e).groups[0];
    assert!(
        g.why.starts_with("the character `工` is not one"),
        "{}",
        g.why
    );
    assert_eq!(g.lines[0].text, "(工具)");
    // A controller that reads any character takes it.
    let out = post(
        &job(vec![toolpath("工具", 1, pocket())]),
        &compiled("[output]\ncharacters = 'unicode'"),
    )
    .unwrap();
    assert!(lines(&out).contains(&"(工具)"));
}

/// A note with line breaks never ends a line early.
#[test]
fn line_breaks_in_user_text_are_blanks() {
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.notes = "first\nsecond".into();
    let out = post(
        &j,
        &compiled("[blocks.header]\nmode = 'prepend'\nlines = ['([FILE_NOTES])']"),
    )
    .unwrap();
    assert!(lines(&out).contains(&"(first second)"), "{:?}", lines(&out));
    assert_eq!(kinds(&out.warnings), [WarningKind::CharactersReplaced]);
}

#[test]
fn the_engine_writes_its_comments_in_the_posts_first_form() {
    let semi = post(
        &job(vec![toolpath("A (b)", 1, pocket())]),
        &compiled(
            "[comments]\nstyles = ['semicolon']\n[blocks.toolpath_start]\nlines = [';[TOOLPATH_NAME]']",
        ),
    )
    .unwrap();
    let l = lines(&semi);
    assert_eq!(
        &l[..2],
        [
            format!(";FluutCAM {}", env!("CARGO_PKG_VERSION")),
            ";Post: c".into()
        ]
    );
    // In a comment to the end of the line, parentheses are only text.
    assert!(l.contains(&";A (b)"), "{l:?}");
    assert!(semi.warnings.is_empty(), "{:?}", semi.warnings);
    // A colon comment line is never numbered: the colon must start it.
    let colon = post(
        &job(vec![toolpath("A", 1, pocket())]),
        &compiled(
            "[comments]\nstyles = ['colon_line']\n[line_numbering]\nenabled = true\n\
             [blocks.toolpath_start]\nlines = [':[TOOLPATH_NAME]']",
        ),
    )
    .unwrap();
    let l = lines(&colon);
    assert_eq!(
        &l[..2],
        [
            format!(":FluutCAM {}", env!("CARGO_PKG_VERSION")),
            ":Post: c".into()
        ]
    );
    assert!(l.contains(&":A"), "{l:?}");
    assert!(l.contains(&"N10 G21 G90"), "{l:?}");
}

#[test]
fn parentheses_in_pairs_stay_where_the_controller_nests_comments() {
    let out = post(
        &job(vec![toolpath("A (b) c)", 1, pocket())]),
        &compiled("[comments]\nnesting = true"),
    )
    .unwrap();
    assert!(lines(&out).contains(&"(A (b) c])"), "{:?}", lines(&out));
    assert_eq!(kinds(&out.warnings), [WarningKind::CommentTextReshaped]);
    assert!(
        out.warnings[0].details()[0].ends_with("has no partner, so it would end the comment early")
    );
}

/// Text passed through is code the user wrote: it gets no comment
/// reshaping and none of the post's replacements, so the dialect check
/// reads it as written.
#[test]
fn text_passed_through_is_not_reshaped() {
    let nc = "[output.substitute_values]\n'P' = 'Q'\n\
              [blocks.manual_nc]\nlines = [\
              { when = \"marker.kind == 'pass_through'\", line = '[COMMENT]' },\
              { when = \"marker.kind == 'comment'\", line = '([COMMENT])' }]";
    let m = |kind| Segment::Marker { kind };
    let r = one_pass(vec![
        m(MarkerKind::PassThrough("G4 P1 (wait)".into())),
        m(MarkerKind::Comment("Check (twice)".into())),
    ]);
    let l = all_lines(&[nc], r);
    assert!(l.contains(&"G4 P1 (wait)".to_owned()), "{l:?}");
    assert!(l.contains(&"(Check [twice])".to_owned()), "{l:?}");
}

#[test]
fn line_numbers_restart_after_the_highest_with_a_warning() {
    let x = "[line_numbering]\nenabled = true\nstart = 1\nincrement = 1\nmaximum = 9";
    let out = post(&job(vec![toolpath("A", 1, pocket())]), &compiled(x)).unwrap();
    let numbers: Vec<&str> = lines(&out)
        .iter()
        .filter_map(|l| l.split_once(' ').map(|(n, _)| n))
        .filter(|n| n.starts_with('N'))
        .collect();
    assert_eq!(
        &numbers[..11],
        [
            "N1", "N2", "N3", "N4", "N5", "N6", "N7", "N8", "N9", "N1", "N2"
        ]
    );
    let w = &out.warnings;
    assert_eq!(kinds(w), [WarningKind::LineNumbersRestarted]);
    assert_eq!(w[0].count, 1);
    assert!(
        w[0].details()[0]
            .ends_with("the controller's highest line number is 9 (line_numbering.maximum)"),
        "{:?}",
        w[0].details()
    );
}

// ---- Path control (#85) ----

/// The lines of the first file between the header and the first Setup, and
/// the warnings, of built-in post `id` with `extra`.
fn path_lines(id: &str, extra: &str) -> (Vec<String>, Vec<PostWarning>) {
    let out = post(&styled(Style::OneFilePerTool), &builtin(id, extra)).unwrap();
    let l = file_lines(&out, 0);
    let from = l.iter().position(|x| x.starts_with("G17")).unwrap();
    let to = l.iter().position(|x| x.starts_with("G54")).unwrap();
    let mid = l[from + 1..to]
        .iter()
        .filter(|x| !x.starts_with('('))
        .map(|x| (*x).to_owned())
        .collect();
    let warnings = other_warnings(&out).into_iter().cloned().collect();
    (mid, warnings)
}

fn path_options(mode: &str, tolerance: f64) -> String {
    format!(
        "[options.path_control]\nvalue = '{mode}'\n\
         [options.blend_tolerance]\nvalue = {tolerance:?}\n"
    )
}

#[test]
fn path_control_is_written_after_the_header() {
    let lines = |id: &str, extra: &str| {
        let (l, w) = path_lines(id, extra);
        assert!(w.is_empty(), "{w:?}");
        l
    };
    // The root leaves the controller as it is; LinuxCNC blends within 0.01.
    assert!(lines("fluut/gcode", "").is_empty());
    assert_eq!(lines("fluut/linuxcnc", ""), ["G64 P0.01"]);
    let with = |mode, tol| lines("fluut/linuxcnc", &path_options(mode, tol));
    assert!(with("none", 0.01).is_empty());
    assert_eq!(with("exact_stop", 0.01), ["G61.1"]);
    assert_eq!(with("blend", 0.0), ["G64"]);
    assert_eq!(with("blend", 0.05), ["G64 P0.05"]);
}

/// Every file is a program of its own: each sets the path control.
#[test]
fn path_control_is_in_every_file() {
    let out = post(
        &styled(Style::OneFilePerTool),
        &builtin("fluut/linuxcnc", ""),
    )
    .unwrap();
    assert_eq!(out.files.len(), 2);
    for f in &out.files {
        assert_eq!(f.matches("G64 P0.01").count(), 1);
    }
}

/// A controller with no G61.1 (Mach3, Centroid) stops with G61.
#[test]
fn exact_stop_is_g61_where_there_is_no_g61_1() {
    let mach = format!(
        "[path_control]\ncodes = ['G61', 'G64']\n{}",
        path_options("exact_stop", 0.0)
    );
    assert_eq!(path_lines("fluut/gcode", &mach).0, ["G61"]);
}

/// The tolerance option is in mm: the post says in which unit its
/// controller reads it. PathPilot reads inches in a program in mm.
#[test]
fn the_blend_tolerance_is_in_the_controllers_unit() {
    let opts = path_options("blend", 0.01);
    let pilot = format!("[path_control]\ntolerance = 'inch'\n{opts}");
    assert_eq!(path_lines("fluut/linuxcnc", &pilot).0, ["G64 P0.000394"]);
    let inch = format!("[output]\nunits = 'inch'\n{opts}");
    assert_eq!(path_lines("fluut/linuxcnc", &inch).0, ["G64 P0.000394"]);
    let pilot_inch = format!("[path_control]\ntolerance = 'inch'\n{inch}");
    assert_eq!(
        path_lines("fluut/linuxcnc", &pilot_inch).0,
        ["G64 P0.000394"]
    );
}

/// What the controller does not have is left out, with one warning for the
/// program, however many files it has.
#[test]
fn path_control_the_controller_does_not_have_is_left_out_with_a_warning() {
    for mode in ["exact_stop", "blend"] {
        let (l, w) = path_lines("fluut/grbl", &path_options(mode, 0.01));
        assert!(l.is_empty(), "{l:?}");
        assert_eq!(w.len(), 1, "{w:?}");
        assert_eq!(w[0].kind, WarningKind::PathControlDropped);
        assert_eq!(w[0].summary(), "path control left out: 1 time");
        assert!(w[0].details()[0].contains("path_control.codes"), "{w:?}");
    }
    let (l, w) = path_lines("fluut/grbl", &path_options("none", 0.01));
    assert!(l.is_empty() && w.is_empty(), "{l:?} {w:?}");
    // No block to write it.
    let (l, w) = path_lines("fluut/linuxcnc", "[blocks.path_control]\nmode = 'remove'");
    assert!(l.is_empty(), "{l:?}");
    assert!(w[0].details()[0].contains("`path_control` block"), "{w:?}");
}

/// Mach3 and Centroid blend, but read no tolerance: G64 is written without
/// it, with a warning.
#[test]
fn a_blend_tolerance_the_controller_does_not_read_is_left_out_with_a_warning() {
    let none = "[path_control]\ntolerance = 'none'\n";
    let (l, w) = path_lines(
        "fluut/linuxcnc",
        &format!("{none}{}", path_options("blend", 0.01)),
    );
    assert_eq!(l, ["G64"]);
    assert_eq!(w.len(), 1, "{w:?}");
    assert_eq!(w[0].kind, WarningKind::BlendToleranceDropped);
    assert_eq!(w[0].summary(), "blend tolerance left out: 1 time");
    let (l, w) = path_lines(
        "fluut/linuxcnc",
        &format!("{none}{}", path_options("blend", 0.0)),
    );
    assert_eq!(l, ["G64"]);
    assert!(w.is_empty(), "{w:?}");
}

/// The machine's Z zero is the table on many controllers (#39): where the
/// post says so, a machine that does not give its Z travel retracts in work
/// coordinates, never to `G53 G0 Z0`.
#[test]
fn a_retract_in_machine_coordinates_waits_for_the_z_travel() {
    let p = builtin("fluut/gcode", "[machine_moves]\nneeds_z_top = true");
    let mut j = styled(Style::Pause);
    j.machine.z_top = None;
    let out = post(&j, &p).unwrap();
    // The park (G30) is a move in machine coordinates too.
    let kinds: Vec<_> = other_warnings(&out).iter().map(|w| w.kind).collect();
    assert_eq!(kinds, [WarningKind::RetractsInWorkCoordinates]);
    assert!(!out.files[0].contains("G53"), "{}", out.files[0]);
    j.machine.z_top = Some(80.0);
    let out = post(&j, &p).unwrap();
    assert!(other_warnings(&out).is_empty(), "{:?}", out.warnings);
    assert!(out.files[0].contains("\nG53 G0 Z80\n"), "{}", out.files[0]);
}

/// An option in mm or mm/min is a length or a feed (#39): a program in
/// inches gets it in inches. Other options are written as they are.
#[test]
fn options_in_mm_are_written_in_the_programs_unit() {
    let o = "[options.travel]\ntype = 'number'\ndefault = 2540\nunit = 'mm/min'\nhelp = 'f'\n\
             [options.up]\ntype = 'number'\ndefault = 12.7\nunit = 'mm'\nhelp = 'z'\n\
             [options.wait]\ntype = 'number'\ndefault = 2\nunit = 's'\nhelp = 's'\n\
             [blocks.footer]\nlines = ['G1 Z[option.up] F[option.travel]', 'G4 P[option.wait]']";
    let j = job(vec![toolpath("A", 1, pocket())]);
    let t = post(&j, &builtin("fluut/gcode", o)).unwrap().files[0].clone();
    assert!(t.contains("\nG1 Z12.7 F2540\nG4 P2\n"), "{t}");
    let inch = format!("mixins = ['fluut/mixin/inch@1']\n{o}");
    let t = post(&j, &builtin("fluut/gcode", &inch)).unwrap().files[0].clone();
    assert!(t.contains("\nG1 Z0.5 F100\nG4 P2\n"), "{t}");
}

/// A controller whose G53 is a rapid of its own (Centroid, #40): the engine
/// writes no G0 beside it, in the retract and in the park.
#[test]
fn g53_moves_alone_where_the_post_says_so() {
    let body = "[machine_moves]\ng53_alone = true\n[park]\nmethod = 'g53'\nposition = [10, 20]";
    let mut j = job(vec![toolpath("A", 1, pocket())]);
    j.machine.park_at_end = true;
    j.machine.homed = true;
    j.machine.z_top = Some(-2.0);
    let out = post(&j, &builtin("fluut/gcode", body)).unwrap();
    assert!(
        out.files[0].contains("\nM5\nG53 Z-2\nG53 X10 Y20\nM30\n"),
        "{}",
        out.files[0]
    );
}

/// No number is no tool, in every tool change style (#196).
#[test]
fn a_tool_without_a_number_is_refused() {
    for style in Style::ALL {
        let mut j = styled(style);
        j.setups[0].toolpaths[2].tool.number = 0;
        for id in ["fluut/linuxcnc", "fluut/grbl", "fluut/gcode"] {
            let e = post(&j, &builtin(id, "")).unwrap_err();
            assert!(matches!(e, EmitError::NoToolNumber { .. }), "{e}");
            let e = e.to_string();
            let t = &j.setups[0].toolpaths[2];
            assert!(e.contains(&t.tool.name) && e.contains(&t.name), "{e}");
        }
    }
    // A stop has no tool.
    let mut j = styled(Style::OneFilePerTool);
    let stop = Segment::Marker {
        kind: MarkerKind::Stop,
    };
    j.setups[0]
        .toolpaths
        .push(toolpath("Stop", 0, one_pass(vec![stop])));
    post(&j, &builtin("fluut/linuxcnc", "")).unwrap();
}
