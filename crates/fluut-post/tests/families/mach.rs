// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output and declarations of the Mach3, Mach4 and UCCNC posts (#38,
//! D18).

use super::{fallbacks, golden, golden_job, golden_styled, passes_its_dialect, reference, tapping};
use fluut_model::machine::{ToolChangeStyle as S, TouchPlate};
use fluut_model::{DefRef, MemStore};
use fluut_path::{CycleKind, Segment};
use fluut_post::builtin::builtin_store;
use fluut_post::post::{
    ArcPlane as P, BlendTolerance as T, CentreMode, CommentStyle as C, CoolantKind as K,
    LengthMethod, OptionalStopMethod as M, ParkMethod,
};
use fluut_post::{Post, PostJob, PostOutput, WarningKind, post, resolve_post};

const THREE: [&str; 3] = ["fluut/mach3", "fluut/mach4", "fluut/uccnc"];
const ALL: [&str; 6] = [
    "fluut/mach3",
    "fluut/mach3-4x",
    "fluut/mach4",
    "fluut/mach4-4x",
    "fluut/uccnc",
    "fluut/uccnc-4x",
];
const STOP: &str = "M0 (Check T";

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

fn text(store: &MemStore, id: &str) -> String {
    output(store, id, |_| {}).files.concat()
}

/// Every drilling cycle of the program dwells for `seconds`.
fn dwell_in_cycles(job: &mut PostJob, seconds: f64) {
    for tp in job.setups.iter_mut().flat_map(|s| &mut s.toolpaths) {
        let mut passes = tp.result.passes().to_vec();
        for seg in passes.iter_mut().flat_map(|p| &mut p.segments) {
            if let Segment::Cycle { cycle, .. } = seg
                && matches!(cycle.kind, CycleKind::Spot | CycleKind::Bore)
            {
                cycle.dwell_s = Some(seconds);
            }
        }
        tp.result = std::sync::Arc::new(fluut_path::ToolpathResult::new(passes).unwrap());
    }
}

#[test]
fn mach_family_declarations() {
    let s = builtin_store();
    for id in ALL {
        let p = load(&s, id);
        let uccnc = id.contains("uccnc");
        let axes = if id.ends_with("4x") { "XYZA" } else { "XYZ" };
        assert_eq!(p.axes().join(""), axes, "{id}");
        assert_eq!(p.tool_change.styles, S::ALL, "{id}");
        assert!(!p.tool_change.m6_note.is_empty(), "{id}");
        assert_eq!(p.tool_length.method, LengthMethod::G43H, "{id}");
        assert!(p.declares_block("tool_length"), "{id}");
        assert!(!p.tool_length.touch_off_g43, "{id}");
        assert_eq!(p.arcs.centre_mode, CentreMode::IjkIncremental, "{id}");
        let limits = CentreMode::ALL.map(|m| p.arcs.max_sweep_deg.of(m));
        assert_eq!(limits, [360.0, 0.0, 180.0], "{id}");
        assert_eq!(p.helix.planes, [P::XY, P::XZ, P::YZ], "{id}");
        let codes: &[&str] = if uccnc {
            &["G61", "G61.1", "G64"]
        } else {
            &["G61", "G64"]
        };
        assert_eq!(p.path_control.codes, codes, "{id}");
        assert_eq!(p.path_control.tolerance, T::None, "{id}");
        assert_eq!(p.coolant.kinds, [K::Flood, K::Mist], "{id}");
        let stop = if uccnc { M::Stop } else { M::Native };
        assert_eq!(p.optional_stop.method, stop, "{id}");
        assert_eq!(p.comments.styles, [C::Parentheses], "{id}");
        assert!(!p.comments.nesting, "{id}");
        // The longest line is documented for Mach3 alone.
        let line = if id.contains("mach3") { 256 } else { 80 };
        assert_eq!(p.output.max_line_length, line, "{id}");
        assert_eq!(p.line_numbering.maximum, 99_999, "{id}");
        // G31 probes on all three, not G38.2.
        assert!(p.machine_moves.g53 && !p.probe.g38_2, "{id}");
        assert_eq!(p.park.method, ParkMethod::G53, "{id}");
        assert_eq!(p.park.position, Some([0.0, 0.0]), "{id}");
        for c in ["drill", "spot", "peck", "chip_break", "ream"] {
            assert!(p.declares_block(&format!("cycle_{c}")), "{id}: {c}");
        }
        let mach3 = id.contains("mach3");
        assert_eq!(p.declares_block("cycle_bore"), mach3, "{id}");
        assert_eq!(p.declares_block("cycle_tap"), !uccnc, "{id}");
        let max_angle = if id.ends_with("4x") { 360.0 } else { 0.0 };
        assert_eq!(p.dialect.as_ref().unwrap().max_angle, max_angle, "{id}");
    }
}

#[test]
fn mach3() {
    golden("mach3", &builtin_store(), "fluut/mach3");
}

#[test]
fn mach4() {
    golden("mach4", &builtin_store(), "fluut/mach4");
}

#[test]
fn uccnc() {
    golden("uccnc", &builtin_store(), "fluut/uccnc");
}

#[test]
fn four_axes() {
    let s = builtin_store();
    for id in ["mach3-4x", "mach4-4x", "uccnc-4x"] {
        golden(id, &s, &format!("fluut/{id}"));
    }
}

/// The angles beyond 360 degrees on a machine whose axis settings are known
/// to be off: the limit is lifted, and the wrap turns 1.5 times.
#[test]
fn four_axes_without_the_limit() {
    for id in ["mach3-4x", "mach4-4x", "uccnc-4x"] {
        let base = format!("fluut/{id}");
        let s = own(&base, "[dialect]\nmax_angle = 0");
        let name = format!("{id}-any-angle");
        let out = golden_job(&name, &s, "test/own", |_| {}, &fallbacks(&base));
        assert!(out.files[0].contains(" A540 "), "{id}: {}", out.files[0]);
    }
}

/// Each 4-axis program says at its top which settings of the axis it needs.
#[test]
fn four_axis_programs_name_the_settings_of_the_axis() {
    let s = builtin_store();
    for (id, want) in [
        (
            "fluut/mach3-4x",
            "(Rotary A: Rot 360 rollover and Ang Short Rot on G0 must be off)",
        ),
        (
            "fluut/mach4-4x",
            "(Rotary A: its rollover must be off in Mach4)",
        ),
        (
            "fluut/uccnc-4x",
            "(Rotary A: Roll over on 360 must be off in the axis setup)",
        ),
    ] {
        for f in output(&s, id, |j| j.machine.tool_change = S::OneFilePerTool).files {
            let at = |l: &str| f.lines().position(|x| x == l);
            assert!(at(want).unwrap() < at("G93").unwrap_or(usize::MAX), "{f}");
        }
    }
}

#[test]
fn pause() {
    let s = builtin_store();
    for id in ["mach3", "mach4", "uccnc"] {
        let name = format!("{id}-pause");
        golden_styled(&name, &s, &format!("fluut/{id}"), S::Pause);
    }
}

#[test]
fn one_file_per_tool() {
    let s = builtin_store();
    for id in ["mach3", "mach4", "uccnc"] {
        let name = format!("{id}-file-per-tool");
        golden_styled(&name, &s, &format!("fluut/{id}"), S::OneFilePerTool);
    }
}

/// A touch plate becomes a stop, with a warning, and the machine parks in
/// machine coordinates: never with G28 or G30, which may move A too.
#[test]
fn a_touch_plate_is_a_stop_and_the_park_is_g53() {
    let s = builtin_store();
    for id in ALL {
        let out = output(&s, id, |j| {
            j.machine.tool_change = S::Pause;
            j.machine.z_top = Some(0.0);
            j.machine.park_at_end = true;
            j.machine.reprobe_z = true;
            j.machine.touch_plate = Some(TouchPlate {
                position: [-20.0, -20.0],
                thickness: 12.7,
                probe_feed: 60.0,
                max_depth: 50.0,
            });
        });
        assert!(
            out.warnings
                .iter()
                .any(|w| w.kind == WarningKind::ProbesAsPrompts),
            "{id}"
        );
        let t = out.files.concat();
        let park = "\nG53 G0 Z0\nG53 G0 X0 Y0\n";
        assert!(t.contains(&format!("{park}M0 (Change to T2")), "{id}: {t}");
        assert!(t.contains(&format!("{park}M30\n")), "{id}: {t}");
        for code in ["G28", "G30", "G91 ", "G38", "G10", "G31"] {
            assert!(!t.contains(code), "{id}: {code}");
        }
    }
}

/// Every file sets the modes a program before it may have changed. The arc
/// centres are set by code where there is one, so the IJ setting of Mach3
/// does not matter.
#[test]
fn every_file_sets_its_modes() {
    let s = builtin_store();
    for (id, want) in [
        ("fluut/mach3", "\nG21\nG17 G40 G49 G80 G90 G94\nG91.1\n"),
        ("fluut/mach4", "\nG21\nG17 G40 G49 G80 G90 G94 G97\nG91.1\n"),
        ("fluut/uccnc", "\nG94\nG17 G40 G49 G80 G90\n"),
    ] {
        let out = output(&s, id, |j| j.machine.tool_change = S::OneFilePerTool);
        assert!(out.files.len() > 1, "{id}");
        for f in &out.files {
            let modes = f.find(want).unwrap_or_else(|| panic!("{id}: {f}"));
            let arc = f.find("G3 ").or(f.find("G2 ")).unwrap_or(f.len());
            assert!(modes < arc, "{id}: {f}");
        }
    }
}

/// UCCNC has no G20 and G21: a program names its unit in a comment and is
/// never written with a code UCCNC would not read.
#[test]
fn uccnc_names_its_unit_in_a_comment() {
    let codes = |t: &str| {
        t.lines()
            .map(|l| l.split('(').next().unwrap())
            .any(|l| l.contains("G20") || l.contains("G21"))
    };
    let mm = text(&builtin_store(), "fluut/uccnc");
    assert!(mm.contains("\n(Unit G21: G21 is mm, G20 is inch."), "{mm}");
    assert!(!codes(&mm), "{mm}");
    let s = own("fluut/uccnc", "mixins = ['fluut/mixin/inch@1']");
    let want = fallbacks("fluut/uccnc");
    let out = golden_job("uccnc-inch", &s, "test/own", |_| {}, &want);
    let inch = &out.files[0];
    assert!(
        inch.contains("\n(Unit G20: G21 is mm, G20 is inch."),
        "{inch}"
    );
    assert!(!codes(inch), "{inch}");
    // 110 mm.
    assert!(
        mm.contains("X110 ") && inch.contains("X4.3307 "),
        "{mm}{inch}"
    );
}

/// The dwell of a manual NC item, of the start delay and of the cycles, in
/// the unit the controller reads. The header says which one the program has.
#[test]
fn dwells_are_in_the_controllers_unit() {
    const DELAY: &str = "[options.spindle_start_delay]\nvalue = 2.5\n";
    let unit = |u: &str| format!("{DELAY}[options.dwell_units]\nvalue = '{u}'");
    let half = |j: &mut PostJob| dwell_in_cycles(j, 0.5);
    for (base, body, dwell, spot, says) in [
        (
            "fluut/mach3",
            DELAY.to_owned(),
            "G4 P2.5",
            Some("P0.5"),
            "(Dwells in seconds:",
        ),
        (
            "fluut/mach3",
            unit("milliseconds"),
            "G4 P2500",
            None,
            "(Dwells in ms:",
        ),
        (
            "fluut/uccnc",
            DELAY.to_owned(),
            "G4 P2500",
            Some("P500"),
            "(Dwells in ms:",
        ),
        (
            "fluut/uccnc",
            unit("seconds"),
            "G4 P2.5",
            None,
            "(Dwells in seconds:",
        ),
    ] {
        let s = own(base, &body);
        let t = output(&s, "test/own", half).files.concat();
        assert_eq!(t.matches("\n(Dwells in ").count(), 1, "{base}");
        assert!(t.contains(&format!("\n{says}")), "{base}: {t}");
        assert!(t.contains(&format!(" M3\n{dwell}\n")), "{base}: {t}");
        let g82: Vec<&str> = t.lines().filter(|l| l.contains("G82 ")).collect();
        match spot {
            Some(p) => {
                assert!(!g82.is_empty(), "{base}: {t}");
                assert!(g82.iter().all(|l| l.contains(p)), "{base}: {g82:?}");
            }
            // The cycle's own dwell may be in either unit: moves instead.
            None => {
                assert!(g82.is_empty() && !t.contains("G86"), "{base}: {t}");
                let half = if dwell == "G4 P2500" {
                    "G4 P500"
                } else {
                    "G4 P0.5"
                };
                assert!(t.contains(&format!("\n{half}\n")), "{base}: {t}");
            }
        }
    }
}

/// Mach4 reads a P without a decimal point as milliseconds, by the later
/// edition of its guide, and one with it as seconds, by both.
#[test]
fn mach4_dwells_always_have_a_decimal_point() {
    let s = own("fluut/mach4", "[options.spindle_start_delay]\nvalue = 2\n");
    let t = output(&s, "test/own", |j| dwell_in_cycles(j, 1.0))
        .files
        .concat();
    assert!(t.contains(" M3\nG4 P2.000\n"), "{t}");
    assert!(t.contains("G82 ") && t.contains(" P1.000"), "{t}");
    for l in t.lines().map(|l| l.split('(').next().unwrap()) {
        for w in l.split_whitespace().filter(|w| w.starts_with('P')) {
            assert!(w.contains('.'), "{l}");
        }
    }
    let p = load(&s, "fluut/mach4");
    assert_eq!(p.options["dwell_units"].choices, ["seconds"]);
}

/// Mach3 can be set to ignore M6, and so can UCCNC; what Mach4 does without
/// a macro is not documented. So a stop follows each M6, with the spindle
/// off, and the length after it.
#[test]
fn each_m6_is_followed_by_a_stop_with_the_spindle_off() {
    let s = builtin_store();
    for id in ALL {
        for style in [S::M6TouchOff, S::M6ToolTable] {
            let t = output(&s, id, |j| j.machine.tool_change = style)
                .files
                .concat();
            let lines: Vec<&str> = t.lines().collect();
            let (mut changes, mut spindle) = (0, false);
            for (i, l) in lines.iter().enumerate() {
                if l.ends_with(" M3") {
                    spindle = true;
                } else if *l == "M5" {
                    spindle = false;
                } else if *l == "M6" || l.ends_with(" M6") {
                    // On Mach4 the tool stands on the line above.
                    let tool = l.strip_suffix(" M6").unwrap_or(lines[i - 1]);
                    assert_eq!(*l == "M6", id.contains("mach4"), "{id}: {l}");
                    assert!(tool[1..].parse::<u32>().is_ok(), "{id}: {tool}");
                    changes += 1;
                    assert!(!spindle, "{id}: {l}");
                    assert!(lines[i + 1].starts_with(STOP), "{id}: {}", lines[i + 1]);
                    let g43 = format!("G43 H{}", &tool[1..]);
                    assert_eq!(lines[i + 2] == g43, style == S::M6ToolTable, "{id}");
                }
            }
            assert!(changes > 1, "{id}");
            assert_eq!(t.matches(STOP).count(), changes, "{id}");
        }
        for style in [S::OneFilePerTool, S::Pause] {
            let t = output(&s, id, |j| j.machine.tool_change = style)
                .files
                .concat();
            assert!(!t.contains(STOP) && !t.contains("M6\n"), "{id}");
        }
    }
}

#[test]
fn m6_without_the_stop() {
    for id in ["mach3", "mach4", "uccnc"] {
        let base = format!("fluut/{id}");
        let s = own(&base, "[options.stop_after_m6]\nvalue = false");
        let name = format!("{id}-m6-no-stop");
        let out = golden_job(&name, &s, "test/own", |_| {}, &fallbacks(&base));
        assert!(!out.files[0].contains(STOP), "{id}");
    }
}

/// G84 with the feed that fits the pitch, and no dwell: neither guide gives
/// G84 a P. UCCNC's tap is refused (golden.rs).
#[test]
fn taps() {
    let s = builtin_store();
    for id in ["mach3", "mach4"] {
        let name = format!("{id}-tap");
        let out = golden_job(&name, &s, &format!("fluut/{id}"), tapping, &[]);
        assert!(out.files[0].contains("G84 "), "{id}");
    }
}

/// Mach4's M0 and M1 stop the spindle, and the other two do not document it.
/// The spindle turns, and has had its delay, before the program goes on; the
/// stops of a tool change come before the spindle starts anyway.
#[test]
fn the_spindle_turns_again_after_a_stop() {
    for id in THREE {
        let s = own(id, "[options.spindle_start_delay]\nvalue = 3");
        for style in [S::Pause, S::M6ToolTable] {
            let t = output(&s, "test/own", |j| j.machine.tool_change = style)
                .files
                .concat();
            let (mut turns, mut stops) = (false, 0);
            for (i, l) in t.lines().enumerate() {
                let code = l.split('(').next().unwrap().trim();
                match code {
                    "M0" | "M1" => {
                        stops += 1;
                        turns = false;
                    }
                    "M5" => turns = false,
                    c if c.ends_with(" M3") => {
                        assert!(t.lines().nth(i + 1).unwrap().starts_with("G4 P3"), "{id}");
                        turns = true;
                    }
                    _ => {}
                }
                let cuts = ["G1 ", "G2 ", "G3 ", "G99 "];
                assert!(turns || !cuts.iter().any(|c| code.contains(c)), "{id}: {l}");
            }
            assert!(stops > 2, "{id}");
        }
    }
}

/// The path control of the options: no P on any G64, so a tolerance is left
/// out with a warning.
#[test]
fn path_control() {
    for (base, exact) in [
        ("fluut/mach3", "G61"),
        ("fluut/mach4", "G61"),
        ("fluut/uccnc", "G61.1"),
    ] {
        let line = |mode: &str| {
            let s = own(
                base,
                &format!(
                    "[options.path_control]\nvalue = '{mode}'\n\
                     [options.blend_tolerance]\nvalue = 0.05"
                ),
            );
            let out = output(&s, "test/own", |_| {});
            let dropped = out
                .warnings
                .iter()
                .any(|w| w.kind == WarningKind::BlendToleranceDropped);
            assert_eq!(dropped, mode == "blend", "{base}: {mode}");
            let t = out.files.concat();
            t.lines().find(|l| l.starts_with("G6")).map(str::to_owned)
        };
        assert_eq!(line("none"), None, "{base}");
        assert_eq!(line("exact_stop").as_deref(), Some(exact), "{base}");
        assert_eq!(line("blend").as_deref(), Some("G64"), "{base}");
    }
}

/// The numbered work offsets of Mach3 and Mach4.
#[test]
fn numbered_work_offsets() {
    let s = builtin_store();
    for (id, offset) in [("fluut/mach3", "G59 P12"), ("fluut/mach4", "G54.1 P12")] {
        let out = output(&s, id, |j| {
            for s in &mut j.setups {
                s.work_offset = offset.into();
            }
        });
        assert!(out.files[0].contains(&format!("\n{offset}\n")), "{id}");
    }
}

/// `(MSG,text)` is a message on Mach3's screen. No name can make one.
#[test]
fn a_name_is_never_a_message() {
    let s = builtin_store();
    for id in THREE {
        for style in S::ALL {
            let out = output(&s, id, |j| {
                j.setups[0].name = "MSG,setup".into();
                let tp = &mut j.setups[0].toolpaths[0];
                tp.name = "MSG,toolpath".into();
                super::rename_tool(j, "MSG,tool");
                j.machine.tool_change = style;
            });
            for l in out.files.iter().flat_map(|f| f.lines()) {
                assert!(!l.contains("(MSG"), "{id}, {style:?}: {l}");
            }
        }
    }
}
