// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output and declarations of the Masso and Centroid posts (#40,
//! D18).

use super::{golden, golden_job, golden_styled, passes_its_dialect, reference, tapping};
use fluut_model::machine::ToolChangeStyle as S;
use fluut_model::{DefRef, MemStore};
use fluut_path::{CycleKind, Segment};
use fluut_post::builtin::builtin_store;
use fluut_post::post::{
    ArcPlane as P, BlendTolerance as T, CentreMode, CommentStyle as C, CoolantKind as K,
    LengthMethod, OptionalStopMethod as M, ParkMethod,
};
use fluut_post::{Post, PostJob, PostOutput, ToolInfo, WarningKind as W, post, resolve_post};

const MASSO: [&str; 2] = ["fluut/masso", "fluut/masso-4x"];
const CENTROID: [&str; 2] = ["fluut/centroid", "fluut/centroid-4x"];
const ALL: [&str; 4] = [
    "fluut/masso",
    "fluut/masso-4x",
    "fluut/centroid",
    "fluut/centroid-4x",
];
const STYLES: [S; 2] = [S::OneFilePerTool, S::M6ToolTable];

fn load(store: &MemStore, id: &str) -> fluut_post::post::Post {
    let r = resolve_post(store, &DefRef::parse(id).unwrap(), None).unwrap();
    Post::load(&r).unwrap().post
}

/// The built-in posts and `test/own`: `base` with `body` on top.
fn own(base: &str, body: &str) -> MemStore {
    let mut s = builtin_store();
    s.insert_toml(&format!(
        "id = 'test/own'\nversion = '1.0'\nextends = '{base}@1'\n{body}"
    ))
    .unwrap();
    s
}

/// The reference program, changed by `edit`, within the post's dialect.
fn output(store: &MemStore, id: &str, edit: impl Fn(&mut PostJob)) -> PostOutput {
    let (cp, job) = reference(store, id, edit);
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{id}: {e}"));
    for f in &out.files {
        passes_its_dialect(id, &cp, f);
    }
    out
}

fn text(store: &MemStore, id: &str, edit: impl Fn(&mut PostJob)) -> String {
    output(store, id, edit).files.concat()
}

fn warned(out: &PostOutput, kind: W) -> bool {
    out.warnings.iter().any(|w| w.kind == kind)
}

/// The line without its comments.
fn code(l: &str) -> &str {
    if l.starts_with([':', ';', '(']) {
        ""
    } else {
        l
    }
}

/// The drilling cycles of `kinds` dwell for `seconds`.
fn dwell_in_cycles(job: &mut PostJob, kinds: &[CycleKind], seconds: Option<f64>) {
    for tp in job.setups.iter_mut().flat_map(|s| &mut s.toolpaths) {
        let mut passes = tp.result.passes().to_vec();
        for seg in passes.iter_mut().flat_map(|p| &mut p.segments) {
            if let Segment::Cycle { cycle, .. } = seg
                && kinds.contains(&cycle.kind)
            {
                cycle.dwell_s = seconds;
            }
        }
        tp.result = std::sync::Arc::new(fluut_path::ToolpathResult::new(passes).unwrap());
    }
}

#[test]
fn masso_and_centroid_declarations() {
    let s = builtin_store();
    for id in ALL {
        let p = load(&s, id);
        let masso = id.contains("masso");
        let axes = if id.ends_with("4x") { "XYZA" } else { "XYZ" };
        assert_eq!(p.axes().join(""), axes, "{id}");
        assert_eq!(p.tool_change.styles, STYLES, "{id}");
        assert!(!p.tool_change.m6_note.is_empty(), "{id}");
        // Masso has no G43: M6 applies the length of its tool table.
        let method = if masso {
            LengthMethod::None
        } else {
            LengthMethod::G43H
        };
        assert_eq!(p.tool_length.method, method, "{id}");
        assert_eq!(p.tool_length.m6_applies_length, masso, "{id}");
        assert_eq!(p.declares_block("tool_length"), !masso, "{id}");
        assert_eq!(p.arcs.centre_mode, CentreMode::IjkIncremental, "{id}");
        let limits = CentreMode::ALL.map(|m| p.arcs.max_sweep_deg.of(m));
        let (sweeps, planes, helixes) = if masso {
            ([180.0, 0.0, 90.0], &[P::XY][..], &[P::XY][..])
        } else {
            let all = &[P::XY, P::XZ, P::YZ][..];
            ([360.0, 360.0, 180.0], all, all)
        };
        assert_eq!(limits, sweeps, "{id}");
        assert_eq!(p.arcs.planes, planes, "{id}");
        assert_eq!(p.helix.planes, helixes, "{id}");
        assert_eq!(p.options.contains_key("arc_form"), !masso, "{id}");
        let codes: &[&str] = if masso { &[] } else { &["G61", "G64"] };
        assert_eq!(p.path_control.codes, codes, "{id}");
        assert_eq!(p.path_control.tolerance, T::None, "{id}");
        assert_eq!(p.coolant.kinds, [K::Flood, K::Mist], "{id}");
        assert_eq!(p.optional_stop.method, M::Native, "{id}");
        let styles: &[C] = if masso {
            &[C::Parentheses]
        } else {
            &[C::Semicolon, C::ColonLine]
        };
        assert_eq!(p.comments.styles, styles, "{id}");
        assert_eq!(p.output.max_line_length, 80, "{id}");
        let dwell = if masso { (0.0, 0.0) } else { (0.01, 327.67) };
        assert_eq!((p.dwell.min, p.dwell.max), dwell, "{id}");
        assert!(p.spindle.restart_after_stop, "{id}");
        assert!(p.machine_moves.g53 && p.machine_moves.needs_z_top, "{id}");
        assert_eq!(p.machine_moves.g53_alone, !masso, "{id}");
        assert!(!p.probe.g38_2, "{id}");
        assert_eq!(p.park.method, ParkMethod::G53, "{id}");
        assert_eq!(p.park.position, Some([0.0, 0.0]), "{id}");
        for c in ["drill", "spot", "peck", "chip_break"] {
            assert!(p.declares_block(&format!("cycle_{c}")), "{id}: {c}");
        }
        for c in ["cycle_ream", "cycle_bore", "cycle_tap", "cutter_comp_left"] {
            assert_eq!(p.declares_block(c), !masso, "{id}: {c}");
        }
        let d = p.dialect.as_ref().unwrap();
        // Masso gives its 4th axis room to go on turning; Centroid does not
        // say what it does with such an angle.
        let max = if id == "fluut/centroid-4x" {
            360.0
        } else {
            0.0
        };
        assert_eq!(d.max_angle, max, "{id}");
        assert_eq!(d.tool_numbers, masso.then_some([1, 100]), "{id}");
    }
}

#[test]
fn masso() {
    golden("masso", &builtin_store(), "fluut/masso");
}

#[test]
fn centroid() {
    golden("centroid", &builtin_store(), "fluut/centroid");
}

#[test]
fn four_axes() {
    let s = builtin_store();
    for id in ["masso-4x", "centroid-4x"] {
        golden(id, &s, &format!("fluut/{id}"));
    }
}

/// Angles beyond 360 degrees on a Centroid machine that is known to take
/// them: the limit is lifted, and the wrap turns 1.5 times, as on Masso.
#[test]
fn angles_beyond_360_degrees() {
    let s = own("fluut/centroid-4x", "[dialect]\nmax_angle = 0");
    let out = golden_job(
        "centroid-4x-any-angle",
        &s,
        "test/own",
        |_| {},
        &[W::RetractsInWorkCoordinates],
    );
    assert!(out.files[0].contains(" A540 "), "{}", out.files[0]);
    let t = text(&builtin_store(), "fluut/masso-4x", |_| {});
    assert!(t.contains(" A540 "), "{t}");
}

/// Each file says at its top which settings of the controller it needs, in
/// comments the operator sees.
#[test]
fn programs_name_the_settings_they_need() {
    let s = builtin_store();
    for (id, want) in [
        (
            "fluut/masso-4x",
            &[
                "(Rotary A: Angular Axis must be on in the axis settings)",
                "(Rotary A: its travel limits must hold every angle here)",
            ][..],
        ),
        (
            "fluut/centroid",
            &[":Arc centres from the start: Parameter 2 bit 0 must be off"][..],
        ),
        (
            "fluut/centroid-4x",
            &[
                ":Arc centres from the start: Parameter 2 bit 0 must be off",
                ":Rotary A: it must be set as a rotary axis (Parameter 94 bit 0)",
            ][..],
        ),
    ] {
        let out = output(&s, id, |j| j.machine.tool_change = S::OneFilePerTool);
        assert!(out.files.len() > 1, "{id}");
        for f in out.files {
            let first = f.lines().position(|l| l.starts_with("G0 ")).unwrap();
            for w in want {
                assert!(f.lines().position(|l| l == *w).unwrap() < first, "{f}");
            }
        }
    }
}

#[test]
fn one_file_per_tool() {
    let s = builtin_store();
    for id in ["masso", "centroid"] {
        let name = format!("{id}-file-per-tool");
        golden_styled(&name, &s, &format!("fluut/{id}"), S::OneFilePerTool);
    }
}

/// Masso skips a whole line for one code it cannot read, so each mode has a
/// line of its own; a comment is never on a line of codes.
#[test]
fn masso_modes_and_comments_have_lines_of_their_own() {
    let s = builtin_store();
    for id in MASSO {
        for style in STYLES {
            for f in output(&s, id, |j| j.machine.tool_change = style).files {
                let modes = "\nG21\nG17\nG40\nG80\nG90\nG94\n";
                assert!(f.find(modes).unwrap() < f.find("\nG0 ").unwrap(), "{f}");
                for l in f.lines().filter(|l| l.contains('(')) {
                    assert!(l.starts_with('(') && l.ends_with(')'), "{l}");
                }
                // The plane is not on the line of an arc.
                assert!(!f.contains("G17 ") && !f.contains("G43"), "{f}");
            }
        }
    }
}

/// Neither controller lets the operator set a zero in a stop, by its
/// documentation, so a machine that is set to pause is refused.
#[test]
fn a_pause_and_a_touch_off_are_refused() {
    let s = builtin_store();
    for id in ALL {
        for style in [S::Pause, S::M6TouchOff] {
            let (cp, job) = reference(&s, id, |j| j.machine.tool_change = style);
            assert!(post(&job, &cp).is_err(), "{id}, {style:?}");
        }
    }
}

/// Masso ignores M6 for the tool it remembers, and CNC12 does what a
/// parameter or a macro says: a stop follows each M6, with the spindle off,
/// and Centroid's length after it.
#[test]
fn each_m6_is_followed_by_a_stop_with_the_spindle_off() {
    let s = builtin_store();
    for id in ALL {
        let t = text(&s, id, |_| {});
        let l: Vec<&str> = t.lines().collect();
        let (mut changes, mut spindle) = (0, false);
        for (i, x) in l.iter().enumerate() {
            if x.ends_with(" M3") {
                spindle = true;
            } else if *x == "M5" {
                spindle = false;
            } else if let Some(tool) = x.strip_suffix(" M6") {
                changes += 1;
                assert!(!spindle, "{id}: {x}");
                assert!(l[i + 1][1..].starts_with("Check T"), "{id}: {}", l[i + 1]);
                assert_eq!(l[i + 2], "M0", "{id}");
                let g43 = format!("G43 H{}", &tool[1..]);
                assert_eq!(l[i + 3] == g43, id.contains("centroid"), "{id}: {t}");
            }
        }
        assert!(changes > 1, "{id}");
        let t = text(&s, id, |j| j.machine.tool_change = S::OneFilePerTool);
        assert!(!t.contains("M6\n") && !t.contains("Check T"), "{id}: {t}");
    }
}

#[test]
fn m6_without_the_stop() {
    for id in ["masso", "centroid"] {
        let s = own(
            &format!("fluut/{id}"),
            "[options.stop_after_m6]\nvalue = false",
        );
        let want = super::fallbacks(&format!("fluut/{id}"));
        let name = format!("{id}-m6-no-stop");
        let out = golden_job(&name, &s, "test/own", |_| {}, &want);
        assert!(!out.files[0].contains("Check T"), "{id}");
    }
}

/// The numbers that are not tools of Masso's spindle: a laser pointer, other
/// spindles, torches and pens. Such a tool stops posting. The number 0 is no
/// tool on any machine (#196).
#[test]
fn a_masso_tool_number_of_another_head_is_refused() {
    let s = builtin_store();
    for number in [101, 111] {
        let (cp, job) = reference(&s, "fluut/masso", |j| {
            let tool = j.setups[0].toolpaths[0].tool.clone();
            for tp in &mut j.setups[0].toolpaths {
                tp.tool = ToolInfo {
                    number,
                    ..tool.clone()
                };
            }
        });
        let e = post(&job, &cp).unwrap_err().to_string();
        assert!(e.contains("T1 to T100"), "{number}: {e}");
    }
}

/// The dwell of a manual NC item, the start delay and the cycles: whole
/// milliseconds on Masso, seconds from 0.01 to 327.67 on Centroid, and no P
/// of 0 there.
#[test]
fn dwells_are_in_the_controllers_unit_and_range() {
    let delay = |s: f64| format!("[options.spindle_start_delay]\nvalue = {s}");
    let kinds = [CycleKind::Spot, CycleKind::Bore];
    let s = own("fluut/masso", &delay(1.2345));
    let t = text(&s, "test/own", |j| dwell_in_cycles(j, &kinds, Some(0.5)));
    assert!(t.contains(" M3\nG4 P1235\n") || t.contains(" M3\nG4 P1234\n"));
    assert!(t.contains("G82 X100 Y0 Z-6 R2 P500\n"), "{t}");
    assert!(t.contains("\nG4 P500\n"), "the bore's, as moves: {t}");
    let s = own("fluut/centroid", &delay(400.0));
    let out = output(&s, "test/own", |j| dwell_in_cycles(j, &kinds, Some(0.5)));
    let t = out.files.concat();
    assert!(t.contains(" M3\nG4 P327.67\n"), "{t}");
    assert!(warned(&out, W::DwellsClamped), "{:?}", out.warnings);
    assert!(t.contains("G82 ") && t.contains("G89 "), "{t}");
    for l in t.lines().filter(|l| l.contains("G82") || l.contains("G89")) {
        assert!(l.contains(" P0.5"), "{l}");
    }
    let t = text(&s, "test/own", |j| dwell_in_cycles(j, &kinds, None));
    assert!(!t.contains("G82") && !t.contains("G89"), "{t}");
    assert!(!t.contains(" P0 ") && !t.contains(" P0\n"), "{t}");
}

/// Every cycle names its first hole. Masso has four of them, and its ream
/// and bore are moves; Centroid's bore is G85 or G89.
#[test]
fn cycles_name_their_first_hole() {
    let s = builtin_store();
    for id in ALL {
        let t = text(&s, id, |_| {});
        let mut n = 0;
        for l in t.lines().filter(|l| l.starts_with("G99 G")) {
            n += 1;
            assert!(l.contains(" X") && l.contains(" Y"), "{id}: {l}");
        }
        assert!(n >= 4, "{id}: {t}");
        assert_eq!(t.contains("G85"), id.contains("centroid"), "{id}");
        assert!(!t.contains("G86") && !t.contains("G89"), "{id}");
    }
}

/// CNC12 taps with the pitch as Q in every line, for rigid tapping, and the
/// feed that fits it. Masso has no tapping cycle (golden.rs).
#[test]
fn centroid_taps() {
    let s = builtin_store();
    let out = golden_job("centroid-tap", &s, "fluut/centroid", tapping, &[]);
    let t = &out.files[0];
    let taps: Vec<&str> = t.lines().filter(|l| l.contains("G84")).collect();
    assert!(taps.len() > 1, "{t}");
    for l in taps {
        for w in [" X", " Y", " Z", " R", " Q1 "] {
            assert!(l.contains(w), "{l}");
        }
    }
}

/// The three arc forms of CNC12: the centre as a position needs the bit of
/// the parameter that its header names, and a radius needs neither.
#[test]
fn centroid_arc_forms() {
    for (form, says) in [
        ("ijk_absolute", Some("Parameter 2 bit 0 must be on")),
        ("r", None),
    ] {
        let s = own(
            "fluut/centroid",
            &format!("[options.arc_form]\nvalue = '{form}'"),
        );
        let name = format!("centroid-arcs-{}", form.replace('_', "-"));
        let out = golden_job(&name, &s, "test/own", |_| {}, &[]);
        let t = &out.files[0];
        match says {
            Some(w) => assert!(t.contains(w), "{t}"),
            None => assert!(!t.contains("Parameter 2"), "{t}"),
        }
        let radius = t
            .lines()
            .any(|l| l.contains("G2 ") && code(l).contains(" R"));
        assert_eq!(radius, form == "r", "{t}");
    }
}

/// Arcs in the XZ and YZ planes are lines on Masso, with a warning, and an
/// arc in XY is at most half a circle.
#[test]
fn masso_arcs() {
    let out = output(&builtin_store(), "fluut/masso", |_| {});
    assert!(warned(&out, W::ArcsAsLines), "{:?}", out.warnings);
    let t = out.files.concat();
    assert!(t.contains("\nG3 ") && !t.contains("G18") && !t.contains("G19"));
}

/// CNC12's own clamp codes, M10 and M11, around each turn. Masso's clamp does
/// not open while the spindle turns, so its codes stop posting.
#[test]
fn the_clamp_of_the_rotary_axis() {
    let s = builtin_store();
    let clamped = |j: &mut PostJob| {
        j.machine.rotary.clamp = Some("M10".into());
        j.machine.rotary.unclamp = Some("M11".into());
    };
    let t = text(&s, "fluut/centroid-4x", clamped);
    assert!(t.contains("\nM11\nG0 A90\nM10\n"), "{t}");
    let (cp, job) = reference(&s, "fluut/masso-4x", clamped);
    let e = post(&job, &cp).unwrap_err().to_string();
    assert!(e.contains("does not accept M1"), "{e}");
}

/// The program ends with its last line on Centroid: M2 would start it again.
/// The spindle and the coolant are off before that.
#[test]
fn the_end_of_the_program() {
    let s = builtin_store();
    for id in CENTROID {
        for f in output(&s, id, |j| j.machine.tool_change = S::OneFilePerTool).files {
            assert!(!f.contains("M30") && !f.contains("M2\n"), "{f}");
            assert_eq!(f.lines().last(), Some("M5"), "{f}");
        }
    }
    for id in MASSO {
        let t = text(&s, id, |_| {});
        assert!(t.ends_with("\nM5\nM30\n"), "{t}");
    }
}

/// The park at the end: in machine coordinates, and the retract too where
/// the machine gives the top of its Z travel; else to the highest safe Z,
/// with a warning. Centroid's G53 has no G0 beside it.
#[test]
fn the_park_is_g53() {
    let s = builtin_store();
    for id in ALL {
        let g53 = if id.contains("masso") {
            "G53 G0"
        } else {
            "G53"
        };
        for top in [Some(-1.0), None] {
            let out = output(&s, id, |j| {
                j.machine.park_at_end = true;
                j.machine.z_top = top;
            });
            let t = out.files.concat();
            assert!(t.contains(&format!("\n{g53} X0 Y0\n")), "{id}: {t}");
            let z = format!("\n{g53} Z-1\n");
            assert_eq!(t.contains(&z), top.is_some(), "{id}: {t}");
            let in_work = warned(&out, W::RetractsInWorkCoordinates);
            assert_eq!(in_work, top.is_none(), "{id}");
            for c in ["G28", "G30", "G91", "G38", "G10"] {
                assert!(!t.contains(c), "{id}: {c}");
            }
        }
    }
}

/// Neither manual says what the spindle does at M0 and M1: it turns, and has
/// had its delay, before the program goes on.
#[test]
fn the_spindle_turns_again_after_a_stop() {
    for id in ALL {
        let s = own(id, "[options.spindle_start_delay]\nvalue = 3");
        let t = text(&s, "test/own", |_| {});
        let (mut turns, mut stops) = (false, 0);
        for (i, l) in t.lines().enumerate() {
            match code(l) {
                "M0" | "M1" => {
                    stops += 1;
                    turns = false;
                }
                "M5" => turns = false,
                c if c.ends_with(" M3") => {
                    assert!(t.lines().nth(i + 1).unwrap().starts_with("G4 P3"), "{id}");
                    turns = true;
                }
                c => {
                    let cuts = ["G1 ", "G2 ", "G3 ", "G99 "];
                    assert!(turns || !cuts.iter().any(|x| c.contains(x)), "{id}: {l}");
                }
            }
        }
        assert!(stops > 2, "{id}");
    }
}

/// Centroid has G61 and G64 without a tolerance, and Masso neither.
#[test]
fn path_control() {
    for (base, exact, blend) in [
        ("fluut/masso", None, None),
        ("fluut/centroid", Some("G61"), Some("G64")),
    ] {
        for (mode, want) in [("none", None), ("exact_stop", exact), ("blend", blend)] {
            let s = own(
                base,
                &format!(
                    "[options.path_control]\nvalue = '{mode}'\n\
                     [options.blend_tolerance]\nvalue = 0.05"
                ),
            );
            let out = output(&s, "test/own", |_| {});
            let t = out.files.concat();
            let line = t.lines().find(|l| l.starts_with("G6"));
            assert_eq!(line, want, "{base}: {mode}");
            // A code Masso does not have, and a tolerance on Centroid, are
            // left out with a warning.
            let more = out.warnings.len() - super::fallbacks(base).len();
            let left_out = mode == "blend" || (mode == "exact_stop" && want.is_none());
            assert_eq!(more > 0, left_out, "{base}: {mode}: {:?}", out.warnings);
        }
    }
}

/// The numbered work offsets.
#[test]
fn numbered_work_offsets() {
    let s = builtin_store();
    for (id, offset) in [("fluut/masso", "G54.1 P12"), ("fluut/centroid", "E12")] {
        let t = text(&s, id, |j| {
            for s in &mut j.setups {
                s.work_offset = offset.into();
            }
        });
        assert!(t.contains(&format!("\n{offset}\n")), "{id}: {t}");
    }
}

/// A name is never a command: MSG is one on Masso, and on Centroid a comment
/// ends with its line.
#[test]
fn a_name_is_never_a_command() {
    let s = builtin_store();
    for id in ALL {
        for style in STYLES {
            let t = text(&s, id, |j| {
                j.setups[0].name = "MSG setup".into();
                let tp = &mut j.setups[0].toolpaths[0];
                tp.name = "x\nM3 S9000".into();
                super::rename_tool(j, "MSG tool ) M3");
                j.machine.tool_change = style;
            });
            for l in t.lines() {
                assert!(!l.starts_with("MSG") && !l.starts_with("(MSG"), "{l}");
                assert!(l != "M3 S9000", "{t}");
                assert!(!l.contains('(') || !code(l).contains('('), "{l}");
            }
        }
    }
}
