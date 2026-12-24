// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output of the posts for RepRapFirmware 3 and Marlin 2 (#39) on
//! the reference suite: every capability they declare, every fallback they
//! rely on, and each option and machine override their comments name. Run
//! with `FLUUT_BLESS=1` to rewrite the files after a deliberate change, then
//! review the diff by eye. The tables of what each built-in post declares
//! are in `golden.rs`.

use fluut_model::DefRef;
use fluut_model::machine::{ToolChangeStyle as Style, TouchPlate};
use fluut_path::{MarkerKind, Pass, PassKind, Segment, ToolpathResult};
use fluut_post::builtin::builtin_store;
use fluut_post::dialect::Checker;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    CompiledPost, Post, PostJob, PostOutput, Provenance, WarningKind as W, post, resolve_post,
};
use std::path::PathBuf;
use std::sync::Arc;

/// `base` with `body` on top.
fn compiled(base: &str, body: &str) -> (CompiledPost, PostJob) {
    let mut s = builtin_store();
    let id = if body.is_empty() {
        base.to_owned()
    } else {
        s.insert_toml(&format!(
            "id = 'test/p'\nversion = '1.0'\nextends = '{base}@1'\n{body}"
        ))
        .unwrap();
        "test/p".to_owned()
    };
    let r = resolve_post(&s, &DefRef::parse(&id).unwrap(), None).unwrap();
    let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
    let job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, &id));
    (cp, job)
}

/// The kinds of the warnings but `MachineCoordinates`, which a program has
/// when, and only when, it moves in machine coordinates (#172).
fn warned(out: &PostOutput) -> Vec<W> {
    let codes = ["G53", "G28", "G30"];
    let moves = |l: &str| {
        let l = l.split([';', '(']).next().unwrap_or_default();
        l.split_whitespace().any(|w| codes.contains(&w))
    };
    let told = |f: &String| f.contains("home the machine before you run this");
    for f in &out.files {
        assert_eq!(f.lines().any(moves), told(f), "{f}");
    }
    let kinds: Vec<W> = out.warnings.iter().map(|w| w.kind).collect();
    let homed = kinds.contains(&W::MachineCoordinates);
    assert_eq!(homed, out.files.iter().any(told), "{kinds:?}");
    kinds
        .into_iter()
        .filter(|k| *k != W::MachineCoordinates)
        .collect()
}

/// The reference program of `base` with `body`, changed by `edit`. Every
/// line passes the post's dialect check, and the warnings are `want`, in any order.
fn run(base: &str, body: &str, edit: impl Fn(&mut PostJob), want: &[W]) -> PostOutput {
    let (cp, mut job) = compiled(base, body);
    edit(&mut job);
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{base}: {e}"));
    let mut kinds = warned(&out);
    let mut want = want.to_vec();
    kinds.sort();
    want.sort();
    assert_eq!(kinds, want, "{base}: {:?}", out.warnings);
    let check = Checker::new(&cp.post);
    for l in out.files.iter().flat_map(|f| f.lines()) {
        check
            .line(l)
            .unwrap_or_else(|f| panic!("{base}: {l}: {f:?}"));
    }
    out
}

fn compare(name: &str, out: &PostOutput) {
    for (k, text) in out.files.iter().enumerate() {
        let file = if out.files.len() == 1 {
            format!("{name}.nc")
        } else {
            format!("{name}.{}.nc", k + 1)
        };
        let path: PathBuf = [env!("CARGO_MANIFEST_DIR"), "tests", "golden", &file]
            .iter()
            .collect();
        if std::env::var_os("FLUUT_BLESS").is_some() {
            std::fs::write(&path, text).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path)
            .unwrap_or_else(|_| panic!("{file} missing: run with FLUUT_BLESS=1"));
        assert_eq!(*text, want, "{file} differs");
    }
}

fn styled(style: Style) -> impl Fn(&mut PostJob) {
    move |j| j.machine.tool_change = style
}

/// The lines of `text` from the first that starts with `from`, `n` of them.
fn lines_from<'a>(text: &'a str, from: &str, n: usize) -> Vec<&'a str> {
    let at = text
        .lines()
        .position(|l| l.starts_with(from))
        .unwrap_or_else(|| panic!("no {from}\n{text}"));
    text.lines().skip(at).take(n).collect()
}

/// The error of posting the reference program changed by `edit`.
fn refused(base: &str, body: &str, edit: impl Fn(&mut PostJob)) -> String {
    let (cp, mut job) = compiled(base, body);
    edit(&mut job);
    post(&job, &cp)
        .expect_err("posting should be refused")
        .to_string()
}

/// A toolpath of manual NC items before the others.
fn markers(kinds: &'static [fn() -> MarkerKind]) -> impl Fn(&mut PostJob) {
    move |j| {
        let segs = kinds
            .iter()
            .map(|k| Segment::Marker { kind: k() })
            .collect();
        let tps = &mut j.setups[0].toolpaths;
        let mut tp = tps[0].clone();
        tp.name = "Notes".into();
        tp.result =
            Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Link, segs)]).expect("markers"));
        tps.insert(0, tp);
    }
}

const REPRAP: &str = "fluut/reprap";
const REPRAP_4X: &str = "fluut/reprap-4x";
const MARLIN: &str = "fluut/marlin";

/// What RepRapFirmware cannot do in the reference program: no coolant codes,
/// and M1 ends the job.
/// The 4-axis program has three work offsets, and the machine of the
/// reference program gives no Z travel (#195).
const REPRAP_4X_WARNS: [W; 3] = [
    W::CoolantDropped,
    W::OptionalStopsAsStops,
    W::RetractsInWorkCoordinates,
];
const REPRAP_WARNS: [W; 2] = [W::CoolantDropped, W::OptionalStopsAsStops];

/// The reference machine changes tools with a T command, and the program
/// waits after each until the tool is confirmed.
#[test]
fn reprap() {
    let out = run(REPRAP, "", |_| {}, &REPRAP_WARNS);
    compare("reprap", &out);
    let t = &out.files[0];
    assert_eq!(
        lines_from(t, "T1", 5),
        [
            "T1",
            "M400",
            "M291 P\"Check that T1 is in the spindle: 6 mm flat\" R\"Tool change\" S3",
            "M3 P0 S18000",
            ";Toolpath: Profile",
        ]
    );
    assert_eq!(t.lines().last(), Some("M2"));
    // CNC mode first: a rapid is slow without it.
    assert_eq!(lines_from(t, "G21", 3), ["G21", "M453", "G17 G90 G94"]);
    for l in t.lines().filter(|l| !l.starts_with(';')) {
        for code in [
            "M0", "M1", "M30", "M6", "M8", "M9", "G28", "G43", "G80", "G92",
        ] {
            assert!(!l.split(' ').any(|w| w == code), "{l}");
        }
    }
}

/// Without the option there is no stop, for a changer that is known to work.
#[test]
fn reprap_goes_on_after_a_tool_change_only_when_asked() {
    let off = "[options.stop_after_tool_change]\nvalue = false";
    let out = run(REPRAP, off, |_| {}, &REPRAP_WARNS);
    let t = &out.files[0];
    assert!(t.contains("\nT2\nM3 P0 "), "{t}");
    assert!(!t.contains("Tool change"), "{t}");
}

/// The pause asks for the tool and then for Z zero, with the jog buttons.
/// The machine does not give its Z travel, so the retract is in work
/// coordinates: machine Z zero can be the table.
#[test]
fn reprap_pause() {
    let mut want = vec![W::RetractsInWorkCoordinates, W::ParksDropped];
    want.extend(REPRAP_WARNS);
    let edit = |j: &mut PostJob| {
        j.machine.tool_change = Style::Pause;
        j.machine.z_top = None;
    };
    let out = run(REPRAP, "", edit, &want);
    compare("reprap-pause", &out);
    let t = &out.files[0];
    assert!(!t.contains("G53"), "{t}");
    assert_eq!(
        lines_from(t, "M291 P\"Change", 5),
        [
            "M291 P\"Change to T2: 5 mm drill\" R\"Tool change\" S3",
            "M291 P\"Jog T2 down to Z zero of G54, then press OK: 5 mm drill\" R\"Set Z zero\" S3 X1 Y1 Z1",
            "M400",
            "G10 L20 Z0",
            "G0 Z25",
        ]
    );
    // With the travel, G53 goes to its top; a touch plate is a message.
    let edit = |j: &mut PostJob| {
        j.machine.tool_change = Style::Pause;
        j.machine.z_top = Some(120.0);
        j.machine.park_at_end = true;
        j.machine.touch_plate = Some(TouchPlate {
            position: [-20.0, -20.0],
            thickness: 12.7,
            probe_feed: 60.0,
            max_depth: 50.0,
        });
    };
    let mut want = vec![W::ParksDropped, W::ProbesAsPrompts];
    want.extend(REPRAP_WARNS);
    let out = run(REPRAP, "", edit, &want);
    let t = &out.files[0];
    assert!(t.contains("\nM5 P0\nM5\nG53 G0 Z120\nM400\n"), "{t}");
    assert!(t.ends_with("\nG53 G0 Z120\nM2\n"), "{t}");
    assert!(!t.contains("G38"), "{t}");
}

#[test]
fn reprap_one_file_per_tool() {
    let out = run(REPRAP, "", styled(Style::OneFilePerTool), &REPRAP_WARNS);
    assert_eq!(out.files.len(), 3);
    compare("reprap-file-per-tool", &out);
    assert!(out.files.iter().all(|t| !t.contains("\nT")), "{out:?}");
}

/// The job stops at an arc whose start and end are not equally far from its
/// centre, by more than 0.0022 mm: every arc is well within it as written,
/// also after an arc that needed more decimals.
#[test]
fn reprap_arcs_have_one_radius_as_written() {
    for (mixins, unit) in [("", 1.0), ("mixins = ['fluut/mixin/inch@1']", 25.4)] {
        let out = run(REPRAP, mixins, |_| {}, &REPRAP_WARNS);
        let (mut at, mut arcs) = ([0.0_f64; 3], 0);
        for l in out.files[0].lines().filter(|l| l.contains('G')) {
            let word = |c: char| {
                l.split(' ')
                    .find_map(|w| w.strip_prefix(c))
                    .and_then(|v| v.parse::<f64>().ok())
            };
            if l.starts_with([';', 'M']) {
                continue;
            }
            let to = [0, 1, 2].map(|k| word(['X', 'Y', 'Z'][k]).unwrap_or(at[k]));
            let centre = ['I', 'J', 'K'].map(word);
            let plane: Vec<usize> = (0..3).filter(|&k| centre[k].is_some()).collect();
            if let [a, b] = plane[..] {
                let c = [a, b].map(|k| at[k] + centre[k].unwrap());
                let r = |p: [f64; 3]| libm::hypot(p[a] - c[0], p[b] - c[1]);
                let off = (r(at) - r(to)).abs() * unit;
                assert!(off <= 0.0016, "{l}: {off} mm");
                arcs += 1;
            }
            at = to;
        }
        // 13: the turn of 359 degrees is written as two halves (#130).
        assert_eq!(arcs, 13);
    }
}

/// Four axes: inverse time for the cuts that turn the part, back to G94
/// after them, and no angle beyond 360 degrees.
#[test]
fn reprap_4x() {
    let out = run(REPRAP_4X, "", |_| {}, &REPRAP_4X_WARNS);
    compare("reprap-4x", &out);
    let t = &out.files[0];
    assert!(t.contains("\nG93\n") && t.contains("\nG94\n"), "{t}");
}

/// The coolant a board has macros for, as the post's comment gives it.
#[test]
fn reprap_coolant_macros() {
    let on = "[coolant]\nkinds = ['flood', 'mist']\n[dialect]\nadd_m_codes = ['M7', 'M8', 'M9']";
    let out = run(REPRAP, on, |_| {}, &[W::OptionalStopsAsStops]);
    let t = &out.files[0];
    assert!(t.contains("\nM8\n") && t.contains("\nM9\n"), "{t}");
}

/// The options: no M453, and another spindle.
#[test]
fn reprap_options() {
    let o = "[options.cnc_mode]\nvalue = false\n[options.spindle_number]\nvalue = 2\n\
             [options.spindle_start_delay]\nvalue = 2.5";
    let out = run(REPRAP, o, |_| {}, &REPRAP_WARNS);
    let t = &out.files[0];
    assert!(!t.contains("M453"), "{t}");
    assert!(
        t.contains("\nM3 P2 S18000\nG4 P2500\n") && t.contains("\nM5 P2\nM5\n"),
        "{t}"
    );
}

/// A name can hold a quote, a semicolon or a code: it stays text.
#[test]
fn reprap_names_are_never_codes() {
    let edit = |j: &mut PostJob| {
        for tp in &mut j.setups[0].toolpaths {
            tp.tool.name = "1/4\" 'V' bit; M30 (x)".into();
            tp.name = "layer\nG0 Z-50".into();
        }
    };
    let mut want = vec![W::CharactersReplaced];
    want.extend(REPRAP_WARNS);
    let out = run(REPRAP, "", edit, &want);
    let t = &out.files[0];
    assert!(
        t.contains(
            "\nM291 P\"Check that T1 is in the spindle: 1/4\"\" ''V'' bit; M30 (x)\" R\"Tool change\" S3\n"
        ),
        "{t}"
    );
    assert!(t.contains("\n;Toolpath: layer G0 Z-50\n"), "{t}");
}

/// The items a user puts in, on both firmwares: a stop waits, a dwell is in
/// milliseconds, and a comment has FluutCAM's own word first.
#[test]
fn manual_items() {
    const ITEMS: &[fn() -> MarkerKind] = &[
        || MarkerKind::Stop,
        || MarkerKind::OptionalStop,
        || MarkerKind::Dwell(1.2345),
        || MarkerKind::Comment("layer (1)".into()),
        || MarkerKind::PassThrough("G4 P20".into()),
    ];
    let out = run(REPRAP, "", markers(ITEMS), &REPRAP_WARNS);
    let stop = "M291 P\"Press OK to go on\" R\"Stop\" S3";
    let first = lines_from(&out.files[0], "G54", 8);
    assert_eq!(
        first[1..],
        [
            "M400",
            stop,
            "M400",
            stop,
            "G4 P1235",
            ";Note: layer (1)",
            "G4 P20"
        ]
    );
    let out = run(MARLIN, "", markers(ITEMS), &MARLIN_WARNS);
    let first = lines_from(&out.files[0], ";Setup", 6);
    assert_eq!(
        first[1..],
        ["M0", "M0", "G4 P1235", ";Note: layer (1)", "G4 P20"]
    );
}

/// Neither manual says what the spindle does at a stop, and the operator may
/// have switched it off there: the program starts it again before the next
/// cut, as for Mach3 (#38). On Marlin that is the same question as at the
/// start of the toolpath, or M3 where the firmware has it. After the last
/// stop nothing is cut, so the spindle is not started only to be stopped.
#[test]
fn the_spindle_starts_again_after_a_stop() {
    let rpm = "[options.spindle_control]\nvalue = 'rpm'";
    for (base, body, stop, on) in [
        (
            REPRAP,
            "",
            "M291 P\"Press OK to go on\" R\"Stop\" S3",
            "M3 P0 S",
        ),
        (
            REPRAP_4X,
            "",
            "M291 P\"Press OK to go on\" R\"Stop\" S3",
            "M3 P0 S",
        ),
        (MARLIN, "", "M0", "M0 Start the spindle: "),
        (MARLIN, rpm, "M0", "M3 S"),
    ] {
        let warns: &[W] = if base == MARLIN {
            &MARLIN_WARNS
        } else if base == REPRAP_4X {
            &REPRAP_4X_WARNS
        } else {
            &REPRAP_WARNS
        };
        let style = if base == MARLIN {
            Style::OneFilePerTool
        } else {
            Style::M6ToolTable
        };
        let text = run(base, body, styled(style), warns).files.concat();
        let l: Vec<&str> = text.lines().collect();
        let stops: Vec<usize> = (0..l.len()).filter(|&i| l[i] == stop).collect();
        assert!(!stops.is_empty(), "{base}: {text}");
        for i in stops {
            let next = |start: &str| l[i + 1..].iter().position(|x| x.starts_with(start));
            let (starts, cuts) = (next(on), next("G1 "));
            assert_eq!(starts.is_some(), cuts.is_some(), "{base}: {text}");
            assert!(starts <= cuts, "{base}: {text}");
        }
    }
}

/// A code with another meaning is refused in a line the user types too.
#[test]
fn a_code_with_another_meaning_stops_the_post() {
    let pass = |line: &'static str| {
        move |j: &mut PostJob| {
            let segs = vec![Segment::Marker {
                kind: MarkerKind::PassThrough(line.into()),
            }];
            j.setups[0].toolpaths[0].result = Arc::new(
                ToolpathResult::new(vec![Pass::new(PassKind::Link, segs)]).expect("a marker"),
            );
        }
    };
    for line in [
        "M0",
        "M1",
        "M30",
        "M7",
        "M8",
        "M9",
        "M48",
        "M60",
        "M106 S255",
        "G28",
        "G28 X Y",
        "G30",
        "G40",
        "G43 H1",
        "G49",
        "G61",
        "G64",
        "G80",
        "G81 Z-5 R2 F100",
        "G92 Z0",
        "T1 M6",
        "G38.2 Z-10 F50",
        "G4 P0.5",
        "(note)",
        "O100",
        "%",
    ] {
        let e = refused(REPRAP, "", pass(line));
        assert!(e.contains("cannot post"), "{line}: {e}");
    }
    for line in [
        "M1",
        "M2",
        "M30",
        "M6",
        "T2",
        "M7",
        "M8",
        "M106 S255",
        "M0 Mount HSS6",
        "G90 G1 X5 F100",
        "G17 G2 X1 I1",
        "G2 X1 I1 F100",
        "G53 G0 Z0",
        "G55",
        "G10",
        "G28 X Y",
        "G30",
        "G80",
        "G92 Z0",
        "G93",
        "G94",
        "G20",
        "G4 P0.5",
        "N10 G0 X1",
        "(note)",
        "G38.2 Z-10 F50",
    ] {
        let e = refused(MARLIN, "", pass(line));
        assert!(e.contains("cannot post"), "{line}: {e}");
    }
}

/// What a default build of Marlin does not have: arcs, G53, coolant, and
/// an M1 that is an option.
const MARLIN_WARNS: [W; 4] = [
    W::ArcsAsLines,
    W::HelixesAsLines,
    W::CoolantDropped,
    W::OptionalStopsAsStops,
];

/// One file for each tool, with lines alone, and the spindle switched by the
/// operator.
#[test]
fn marlin() {
    let out = run(MARLIN, "", |_| {}, &MARLIN_WARNS);
    assert_eq!(out.files.len(), 3);
    compare("marlin", &out);
    for t in &out.files {
        assert!(t.contains("\nG21\nG90\n"), "{t}");
        assert!(t.contains("\nM0 Start the spindle: "), "{t}");
        assert!(t.ends_with("\nM0 Stop the spindle\nM400\n"), "{t}");
        for l in t.lines().filter(|l| !l.starts_with(';')) {
            // One code in each line, and a feed on every move: G0 and G1
            // share it.
            let codes = l
                .split(' ')
                .filter(|w| w.len() > 1 && w.starts_with(['G', 'M', 'T']))
                .count();
            assert_eq!(codes, 1, "{l}");
            if l.starts_with("G0 ") {
                assert!(l.contains(['X', 'Y', 'Z']), "{l}");
                assert!(l.ends_with(" F1500"), "{l}");
            }
            if l.starts_with("G1 ") {
                assert!(l.contains(" F"), "{l}");
            }
            assert!(!l.starts_with("G54") && !l.starts_with("G2 "), "{l}");
            assert!(l.chars().count() <= 95);
        }
    }
}

/// A build with arcs, a spindle in rev/min, work offsets and coolant.
#[test]
fn marlin_with_its_build_options() {
    let o = "[arcs]\nenabled = true\n[helix]\nenabled = true\n\
             [coolant]\nkinds = ['flood', 'mist']\n\
             [work_offsets]\ncodes = ['G54', 'G55', 'G56', 'G57', 'G58', 'G59']\n\
             [dialect]\nadd_m_codes = ['M7', 'M8', 'M9']\n\
             [options.spindle_control]\nvalue = 'rpm'\n\
             [options.work_offset_codes]\nvalue = true\n\
             [options.rapid_feed]\nvalue = 6000";
    let want = [W::ArcsAsLines, W::OptionalStopsAsStops];
    let out = run(MARLIN, o, |_| {}, &want);
    compare("marlin-build-options", &out);
    let t = &out.files[0];
    assert!(t.contains("\nG54\n"), "{t}");
    assert!(t.contains("\nM3 S18000\n") && t.contains("\nM5\n"), "{t}");
    assert!(t.contains("\nG17\nG3 ") || t.contains("\nG17\nG2 "), "{t}");
    assert_eq!(t.matches("G17").count(), 1, "{t}");
    assert!(!t.contains("G18") && !t.contains(" K"), "{t}");
    assert!(t.contains(" F6000\n"), "{t}");
}

/// The styles that change a tool within a program are refused: M0 can be
/// ignored, and T is an extruder.
#[test]
fn marlin_changes_no_tool_within_a_program() {
    for style in [Style::Pause, Style::M6TouchOff, Style::M6ToolTable] {
        let e = refused(MARLIN, "", styled(style));
        assert!(e.contains("it offers: one_file_per_tool"), "{e}");
    }
}

/// Inches need a build option, so the inch mixin alone stops; with the
/// header's unit word, everything is in inches, the rapid feed too.
#[test]
fn marlin_in_inches_only_when_the_firmware_has_them() {
    let inch = "mixins = ['fluut/mixin/inch@1']";
    let e = refused(MARLIN, inch, |_| {});
    assert!(e.contains("G21 sets the controller to mm"), "{e}");
    let o = format!(
        "{inch}\n[blocks.header]\nmode = 'patch'\nreplace_line = {{ units = '[UNITS]' }}\n\
         [options.rapid_feed]\nvalue = 2540"
    );
    let out = run(MARLIN, &o, |_| {}, &MARLIN_WARNS);
    let t = &out.files[0];
    assert!(t.contains("\nG20\nG90\n") && t.contains(" F100\n"), "{t}");
}

/// A name cannot make the stop end by itself: names are in comments.
#[test]
fn marlin_names_are_only_in_comments() {
    let edit = |j: &mut PostJob| {
        for tp in &mut j.setups[0].toolpaths {
            tp.tool.name = "HSS6 P500 \"x\"".into();
            tp.name = "Shop 5 S1".into();
        }
    };
    let out = run(MARLIN, "", edit, &MARLIN_WARNS);
    for l in out.files.iter().flat_map(|t| t.lines()) {
        assert!(
            l.starts_with(';') || !l.contains("HSS6") && !l.contains("Shop"),
            "{l}"
        );
    }
}
