// SPDX-License-Identifier: MIT OR Apache-2.0

//! Golden output of the posts for Tormach PathPilot and PlanetCNC (#36) on
//! the reference suite: every capability they declare and every fallback
//! they rely on. Run with `FLUUT_BLESS=1` to rewrite the files after a
//! deliberate change, then review the diff by eye. The tables of what each
//! built-in post declares are in `golden.rs`.

use fluut_geom::Point3;
use fluut_model::DefRef;
use fluut_model::machine::{ToolChangeStyle as Style, TouchPlate};
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};
use fluut_post::builtin::builtin_store;
use fluut_post::dialect::Checker;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{
    CompiledPost, Post, PostJob, PostOutput, Provenance, WarningKind, post, resolve_post,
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
fn warned(out: &PostOutput) -> Vec<WarningKind> {
    let codes = ["G53", "G28", "G30"];
    let moves = |l: &str| {
        let l = l.split([';', '(']).next().unwrap_or_default();
        l.split_whitespace().any(|w| codes.contains(&w))
    };
    let told = |f: &String| f.contains("home the machine before you run this");
    for f in &out.files {
        assert_eq!(f.lines().any(moves), told(f), "{f}");
    }
    let kinds: Vec<WarningKind> = out.warnings.iter().map(|w| w.kind).collect();
    let homed = kinds.contains(&WarningKind::MachineCoordinates);
    assert_eq!(homed, out.files.iter().any(told), "{kinds:?}");
    kinds
        .into_iter()
        .filter(|k| *k != WarningKind::MachineCoordinates)
        .collect()
}

/// The reference program of `base` with `body`, changed by `edit`. Every
/// line passes the post's dialect check, and the warnings are `want`.
fn run(base: &str, body: &str, edit: impl Fn(&mut PostJob), want: &[WarningKind]) -> PostOutput {
    let (cp, mut job) = compiled(base, body);
    edit(&mut job);
    let out = post(&job, &cp).unwrap_or_else(|e| panic!("{base}: {e}"));
    let kinds = warned(&out);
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

/// Three holes tapped M6 at 450 rev/min, then the reference profile with
/// the same tool and speed, for which no spindle start is written.
fn taps(dwell: Option<f64>) -> impl Fn(&mut PostJob) {
    move |j| {
        let m = |motion, feed| MotionInfo::new(motion, feed, 0.01);
        let at = |x: f64, z: f64| AxisPos::xyz(Point3::new(x, 0.0, z));
        let mut segs = Vec::new();
        let mut cur = at(50.0, 25.0);
        let rapid = |segs: &mut Vec<Segment>, cur: &mut AxisPos, b| {
            let m = m(Motion::Rapid, FeedRef::Rapid);
            segs.push(Segment::Line { a: *cur, b, m });
            *cur = b;
        };
        for x in [50.0, 60.0, 70.0] {
            rapid(&mut segs, &mut cur, at(x, 3.0));
            segs.push(Segment::Cycle {
                at: cur,
                cycle: CycleParams {
                    kind: CycleKind::Tap,
                    top_z: 0.0,
                    depth_z: -12.0,
                    retract_z: 3.0,
                    peck: None,
                    dwell_s: dwell,
                },
                m: m(Motion::Plunge, FeedRef::Plunge),
            });
        }
        rapid(&mut segs, &mut cur, at(70.0, 25.0));
        let tps = &mut j.setups[0].toolpaths;
        tps.truncate(1);
        let mut cut = tps.remove(0);
        cut.spindle_rpm = 450.0;
        let mut tap = cut.clone();
        tap.name = "Tap M6".into();
        tap.tap_pitch = Some(1.0);
        tap.result =
            Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).expect("joined"));
        tps.extend([tap, cut]);
        j.setups.truncate(1);
    }
}

/// The lines of `text` from the first that starts with `from`, `n` of them.
fn lines_from<'a>(text: &'a str, from: &str, n: usize) -> Vec<&'a str> {
    let at = text
        .lines()
        .position(|l| l.starts_with(from))
        .unwrap_or_else(|| panic!("no {from}\n{text}"));
    text.lines().skip(at).take(n).collect()
}

#[test]
fn pathpilot() {
    let out = run("fluut/pathpilot", "", |_| {}, &[]);
    compare("pathpilot", &out);
    let t = &out.files[0];
    // The tolerance of the blend is in inches in a program in mm, and each
    // tool change goes to G30, Z first.
    assert!(
        t.contains("\nG21\n") && t.contains("\nG64 P0.000394\n"),
        "{t}"
    );
    assert_eq!(
        lines_from(t, "G53", 4),
        ["G53 G0 Z0", "G30", "T1 M6", "G43 H1"]
    );
    // Tormach's pages disagree on G86: bores are written as moves.
    assert!(t.contains("G73") && !t.contains("G86"), "{t}");
    // PathPilot refuses G28 and G30 in G91.
    assert!(!t.contains("G91 "), "{t}");
}

#[test]
fn pathpilot_4x() {
    let out = run("fluut/pathpilot-4x", "", |_| {}, &[]);
    compare("pathpilot-4x", &out);
    let t = &out.files[0];
    assert!(t.contains("G93"));
    // G30 could turn A, and an indexed Setup says its angle once.
    assert!(
        t.contains("\nG53 G0 Z0\nT1 M6\n") && !t.contains("G30"),
        "{t}"
    );
}

/// Without the option, the tool is changed where the toolpath ended.
#[test]
fn pathpilot_changes_tools_in_place_when_asked() {
    let off = "[options.clear_before_tool_change]\nvalue = false";
    let out = run("fluut/pathpilot", off, |_| {}, &[]);
    let t = &out.files[0];
    // Up only after the change, on the way to the toolpath (#170).
    assert!(!t.contains("G30") && !t.contains("G53 G0 Z0\nT"), "{t}");
    assert!(t.contains("\nT1 M6\nG43 H1\n"), "{t}");
}

/// A pause parks in machine coordinates, in G90, and so does the end of the
/// program; the touch plate becomes a stop, since Tormach does not document
/// P0 of G10 L20.
#[test]
fn pathpilot_pause() {
    let edit = |j: &mut PostJob| {
        j.machine.tool_change = Style::Pause;
        j.machine.z_top = Some(0.0);
        j.machine.park_at_end = true;
        j.machine.reprobe_z = true;
        j.machine.touch_plate = Some(TouchPlate {
            position: [-20.0, -20.0],
            thickness: 12.7,
            probe_feed: 60.0,
            max_depth: 50.0,
        });
    };
    let out = run("fluut/pathpilot", "", edit, &[WarningKind::ProbesAsPrompts]);
    compare("pathpilot-pause", &out);
    let t = &out.files[0];
    assert!(
        t.contains("\nG53 G0 Z0\nG53 G0 X0 Y0\nM0 (Change to T2"),
        "{t}"
    );
    assert!(!t.contains("G91 ") && !t.contains("G38"), "{t}");
}

#[test]
fn pathpilot_one_file_per_tool() {
    let out = run("fluut/pathpilot", "", styled(Style::OneFilePerTool), &[]);
    assert_eq!(out.files.len(), 3);
    compare("pathpilot-file-per-tool", &out);
}

/// G84 leaves P out where the toolpath has no dwell, since P0 would not wait
/// for the spindle to reverse. The spindle turns forward after each tap.
#[test]
fn pathpilot_taps() {
    let out = run("fluut/pathpilot", "", taps(None), &[]);
    compare("pathpilot-tap", &out);
    assert_eq!(
        lines_from(&out.files[0], "G99 G84", 4),
        ["G99 G84 Z-12 R3 F450", "G80", "M3", "G0 X60 Y0 Z3"]
    );
    let out = run("fluut/pathpilot", "", taps(Some(0.5)), &[]);
    assert!(out.files[0].contains("\nG99 G84 Z-12 R3 P0.5 F450\n"));
    let rigid = "[options.tapping]\nvalue = 'rigid'";
    let out = run("fluut/pathpilot", rigid, taps(None), &[]);
    let t = &out.files[0];
    assert!(t.contains("\nG33.1 Z-12 K1\nG80\nG0 X60"), "{t}");
}

#[test]
fn a_numbered_work_offset() {
    for base in ["fluut/pathpilot", "fluut/planetcnc"] {
        let g54_1 = |j: &mut PostJob| {
            for s in &mut j.setups {
                s.work_offset = "G54.1 P12".into();
            }
        };
        let out = run(base, "", g54_1, &[]);
        assert!(out.files[0].contains("\nG54.1 P12\n"), "{base}");
    }
}

#[test]
fn planetcnc() {
    let out = run("fluut/planetcnc", "", |_| {}, &[]);
    compare("planetcnc", &out);
    let t = &out.files[0];
    // Nothing about blending unless the option asks for it.
    assert!(!t.contains("G64") && !t.contains("G61"), "{t}");
}

/// The feed of a cycle stands before it, never in its line, where it would
/// hold for that cycle alone. So the next cycle and the next cut run at the
/// feed the program says last.
#[test]
fn planetcnc_cycles_do_not_hold_the_feed() {
    let out = run("fluut/planetcnc", "", |_| {}, &[]);
    let t = &out.files[0];
    let cycles: Vec<&str> = t.lines().filter(|l| l.starts_with("G99 G")).collect();
    assert_eq!(cycles.len(), 5, "{t}");
    assert!(cycles.iter().all(|l| !l.contains('F')), "{cycles:?}");
    assert_eq!(lines_from(t, "F150", 2), ["F150", "G99 G81 Z-6 R2"]);
    // Pecks: the first, the others and the way back are all given.
    assert!(
        cycles.contains(&"G99 G83 Z-6 R2 H2.5 Q2.5 D0.5"),
        "{cycles:?}"
    );
    // G73 has a length whose default is not documented: written as moves.
    assert!(!t.contains("G73"), "{t}");
}

#[test]
fn planetcnc_pause() {
    let out = run("fluut/planetcnc", "", styled(Style::Pause), &[]);
    compare("planetcnc-pause", &out);
}

#[test]
fn planetcnc_one_file_per_tool() {
    let out = run("fluut/planetcnc", "", styled(Style::OneFilePerTool), &[]);
    assert_eq!(out.files.len(), 3);
    compare("planetcnc-file-per-tool", &out);
}

/// M6 with a touch off: the length is the operator's or the M6 script's, so
/// no G43 is written over it.
#[test]
fn planetcnc_touch_off_writes_no_length() {
    let out = run("fluut/planetcnc", "", styled(Style::M6TouchOff), &[]);
    let t = &out.files[0];
    assert!(
        t.contains("\nT2 M6\nS2500 M3\n") && !t.contains("G43"),
        "{t}"
    );
}

/// G84 with the pitch as K and no F. PlanetCNC stops the spindle after each
/// hole, so it is started again, with the delay of the option.
#[test]
fn planetcnc_taps() {
    let out = run("fluut/planetcnc", "", taps(None), &[]);
    compare("planetcnc-tap", &out);
    assert_eq!(
        lines_from(&out.files[0], "G99 G84", 4),
        ["G99 G84 Z-12 R3 K1", "G80", "S450 M3", "G0 X60 Y0 Z3"]
    );
    let delay = "[options.spindle_start_delay]\nvalue = 3";
    let out = run("fluut/planetcnc", delay, taps(None), &[]);
    let t = &out.files[0];
    assert_eq!(t.matches("S450 M3\nG4 P3\n").count(), 4, "{t}");
    // The G84 of the reference has no dwell.
    run(
        "fluut/planetcnc",
        "",
        taps(Some(0.5)),
        &[WarningKind::DwellsDropped],
    );
}

#[test]
fn planetcnc_path_control() {
    let line = |body: &str| {
        let out = run("fluut/planetcnc", body, |_| {}, &[]);
        out.files[0]
            .lines()
            .find(|l| l.starts_with("G6"))
            .map(str::to_owned)
    };
    let set = |v: &str, t: f64| {
        line(&format!(
            "[options.path_control]\nvalue = '{v}'\n[options.blend_tolerance]\nvalue = {t:?}"
        ))
    };
    assert_eq!(set("exact_stop", 0.0).as_deref(), Some("G61"));
    assert_eq!(set("blend", 0.05).as_deref(), Some("G64 P0.05"));
}

/// A name can never be one of PlanetCNC's comment commands, such as
/// `(clear)` or `(print,text)`.
#[test]
fn planetcnc_names_are_never_commands() {
    let edit = |j: &mut PostJob| {
        j.setups[0].name = "clear".into();
        let tp = &mut j.setups[0].toolpaths[0];
        tp.name = "print,this".into();
        let number = tp.tool.number;
        let all = j.setups.iter_mut().flat_map(|s| &mut s.toolpaths);
        for tp in all.filter(|tp| tp.tool.number == number) {
            tp.tool.name = "msg,that".into();
        }
    };
    for style in Style::ALL {
        let out = run(
            "fluut/planetcnc",
            "",
            |j| {
                edit(j);
                j.machine.tool_change = style;
            },
            &[],
        );
        let own = [
            "FluutCAM ",
            "Project: ",
            "Post: ",
            "Layers: ",
            "File ",
            "Before you start: ",
            "Moves in machine coordinates: home ",
            "Post hash:",
            "sha256:",
            "Setup: ",
            "Tool: ",
            "First tool",
            "Follows ",
            "Tool ",
            "Toolpath: ",
            "Note: ",
            "Change to ",
            "Set Z ",
        ];
        for l in out.files.iter().flat_map(|f| f.lines()) {
            if let Some((_, c)) = l.split_once('(') {
                assert!(own.iter().any(|o| c.starts_with(o)), "{style:?}: {l}");
            }
        }
    }
}

/// The modes a program before this one may have left changed, in the header
/// of every file (#36).
#[test]
fn every_file_sets_its_modes() {
    for base in [
        "fluut/linuxcnc",
        "fluut/linuxcnc-4x",
        "fluut/pathpilot",
        "fluut/planetcnc",
    ] {
        // Its rotary Setups have work offsets of their own (#180).
        let want: &[WarningKind] = match base {
            "fluut/linuxcnc-4x" => &[WarningKind::ZeroInEachOffset],
            _ => &[],
        };
        let out = run(base, "", styled(Style::OneFilePerTool), want);
        for f in &out.files {
            assert!(
                f.contains("\nG17 G40 G49 G80 G90 G91.1 G94 G97\n"),
                "{base}: {f}"
            );
        }
    }
}
