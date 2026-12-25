// SPDX-License-Identifier: MIT OR Apache-2.0

//! The programs of the built-in posts, run through interpreters that are free
//! to use (issue #130): LinuxCNC's `rs274`, Grbl's parser and grblHAL's. The
//! reference toolpath suite is posted, the interpreter says what way the tool
//! goes, and that way is compared with the toolpath.
//!
//! The interpreters are not on a developer's computer: the tests that need
//! one are ignored, and the CI job `interpreters` runs them with
//! `--include-ignored` and the variables `FLUUT_RS274`, `FLUUT_GRBL`,
//! `FLUUT_GRBLHAL3` and `FLUUT_GRBLHAL4` set. The others check the checker
//! itself and run everywhere.

#[path = "interpreters/compare.rs"]
mod compare;
#[path = "interpreters/expected.rs"]
mod expected;
#[path = "interpreters/trace.rs"]
mod trace;

use compare::{Rules, compare};
use expected::{Options, expected};
use fluut_geom::Point3;
use fluut_model::DefRef;
use fluut_model::machine::ToolChangeStyle as Style;
use fluut_path::{
    AxisPos, CycleKind, CycleParams, FeedRef, Motion, MotionInfo, Pass, PassKind, Segment,
    ToolpathResult,
};
use fluut_post::builtin::builtin_store;
use fluut_post::reference::{SuiteOptions, reference_job};
use fluut_post::{CompiledPost, Post, PostJob, Provenance, post, resolve_post};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use trace::Event;

/// The lengths in the tool table `rs274` reads, mm.
const LENGTHS: [f64; 3] = [50.0, 75.0, 60.0];
/// The diameter the table gives tool 1, for cutter compensation.
const COMP_DIAMETER: f64 = 1.0;
/// Where the work offsets are below machine zero, mm: machine Z0, where a
/// G53 retract goes, is high above the part.
const OFFSET_Z: f64 = -200.0;

fn table_length(tool: u32) -> f64 {
    LENGTHS[tool as usize - 1]
}

fn no_length(_tool: u32) -> f64 {
    0.0
}

#[derive(Copy, Clone, PartialEq, Debug)]
enum Interpreter {
    Rs274,
    Grbl,
    GrblHal3,
    GrblHal4,
}

#[derive(Clone, Debug)]
struct Case {
    interpreter: Interpreter,
    post: &'static str,
    inch: bool,
    style: Style,
    /// TOML of a post of one's own over `post`.
    extra: &'static str,
    reversed: bool,
    tap: bool,
    /// The machine is homed, so the program may use G53 (#172).
    homed: bool,
}

impl Case {
    fn new(interpreter: Interpreter, post: &'static str, inch: bool, style: Style) -> Case {
        Case {
            interpreter,
            post,
            inch,
            style,
            extra: "",
            reversed: false,
            tap: false,
            homed: true,
        }
    }

    /// The case, and the same on a machine that is not homed.
    fn both(self) -> [Case; 2] {
        let not = Case {
            homed: false,
            ..self.clone()
        };
        [self, not]
    }

    fn name(&self) -> String {
        format!(
            "{}{}, {}{}{}{}{}",
            self.post,
            if self.inch { " in inches" } else { "" },
            self.style.as_str(),
            if self.extra.is_empty() {
                String::new()
            } else {
                format!(", with {:?}", self.extra)
            },
            if self.reversed { ", A reversed" } else { "" },
            if self.tap { ", tapping" } else { "" },
            if self.homed { "" } else { ", not homed" },
        )
    }

    /// The program, and the job it was posted from.
    fn posted(&self) -> (Vec<String>, PostJob) {
        let mut store = builtin_store();
        let id = if self.inch || !self.extra.is_empty() {
            let mixins = if self.inch {
                "mixins = ['fluut/mixin/inch@1']\n"
            } else {
                ""
            };
            store
                .insert_toml(&format!(
                    "id = 'test/case'\nversion = '1.0'\nextends = '{}@1'\n{mixins}{}",
                    self.post, self.extra
                ))
                .unwrap();
            "test/case"
        } else {
            self.post
        };
        let r = resolve_post(&store, &DefRef::parse(id).unwrap(), None).unwrap();
        let cp = CompiledPost::compile(Post::load(&r).unwrap()).unwrap();
        let mut job = reference_job(SuiteOptions::for_post(&cp), Provenance::of(&r, id));
        job.machine.tool_change = self.style;
        job.machine.rotary.reversed = self.reversed;
        job.machine.homed = self.homed;
        if self.tap {
            tapping(&mut job);
        }
        let out = post(&job, &cp).unwrap_or_else(|e| panic!("{}: {e}", self.name()));
        (out.files, job)
    }

    fn rules(&self) -> Rules {
        let m6 = matches!(self.style, Style::M6TouchOff | Style::M6ToolTable);
        let rs274 = self.interpreter == Interpreter::Rs274;
        let grblhal = matches!(
            self.interpreter,
            Interpreter::GrblHal3 | Interpreter::GrblHal4
        );
        // LinuxCNC keeps a touch off in its tool table; the plain RS-274/NGC
        // post leaves the length to the operator's touch off.
        let applied = self.style == Style::M6ToolTable
            || (self.style == Style::M6TouchOff && self.post != "fluut/gcode");
        Rules {
            clear_z: 25.0,
            turn_z: 30.0,
            tools: m6,
            pause_at_change: self.style == Style::Pause || (grblhal && m6),
            tlo: if rs274 && applied {
                table_length
            } else {
                no_length
            },
            optional_as_stop: self.interpreter == Interpreter::Grbl,
        }
    }

    fn options(&self) -> Options {
        Options {
            file_per_tool: self.style == Style::OneFilePerTool,
            mist: self.interpreter == Interpreter::Rs274,
            reversed: self.reversed,
            comp_radius: COMP_DIAMETER / 2.0,
        }
    }

    /// Does `files` do what the job says, as the interpreter reads them?
    fn check(&self, files: &[String], job: &PostJob) -> Result<(), String> {
        let want = expected(job, self.options());
        if want.len() != files.len() {
            return Err(format!("{} files and not {}", files.len(), want.len()));
        }
        for (k, (text, items)) in files.iter().zip(&want).enumerate() {
            let events = run(self.interpreter, text)?;
            compare(items, &events, self.rules()).map_err(|e| format!("file {}: {e}", k + 1))?;
        }
        Ok(())
    }
}

/// The toolpath of `golden.rs`: three right-hand M6 x 1 taps, first in line.
fn tapping(job: &mut PostJob) {
    let down = MotionInfo::new(Motion::Plunge, FeedRef::Plunge, 0.01);
    let rapid = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.01);
    let at = |x: f64, z: f64| AxisPos::xyz(Point3::new(x, 0.0, z));
    let tap = CycleParams {
        kind: CycleKind::Tap,
        top_z: 0.0,
        depth_z: -12.0,
        retract_z: 3.0,
        peck: None,
        dwell_s: None,
    };
    let mut segs = Vec::new();
    let mut cur = at(50.0, 25.0);
    for (x, z) in [
        (50.0, 3.0),
        (60.0, 3.0),
        (60.0, 10.0),
        (70.0, 10.0),
        (70.0, 3.0),
    ] {
        let b = at(x, z);
        segs.push(Segment::Line {
            a: cur,
            b,
            m: rapid,
        });
        cur = b;
        if z == 3.0 {
            segs.push(Segment::Cycle {
                at: b,
                cycle: tap,
                m: down,
            });
        }
    }
    segs.push(Segment::Line {
        a: cur,
        b: at(70.0, 25.0),
        m: rapid,
    });
    let mut t = job.setups[0].toolpaths[1].clone();
    t.name = "Tap M6".into();
    t.tool.name = "M6 tap".into();
    t.tool.number = 3;
    t.spindle_rpm = 450.0;
    t.tap_pitch = Some(1.0);
    t.result = Arc::new(ToolpathResult::new(vec![Pass::new(PassKind::Cut, segs)]).unwrap());
    job.setups[0].toolpaths.insert(0, t);
}

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} to the interpreter's program"))
}

/// A folder of its own for one run.
fn scratch() -> PathBuf {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let dir = std::env::temp_dir().join(format!(
        "fluut-interpreters-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn output(mut command: Command) -> Result<String, String> {
    let out = command
        .stderr(Stdio::piped())
        .stdout(Stdio::piped())
        .output()
        .map_err(|e| format!("{command:?}: {e}"))?;
    let mut text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    // `rs274` reports a fault in what it prints; a checker that dies does not.
    if out.status.code().is_none() {
        text.push_str(&format!("\nthe checker died: {}\n", out.status));
    }
    Ok(text)
}

fn rs274(dir: &Path, program: &str) -> Result<Vec<Event>, String> {
    // One at a time: two runs together were seen to die with SIGBUS.
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    let file = |name: &str, text: &str| {
        let p = dir.join(name);
        std::fs::write(&p, text).unwrap();
        p
    };
    let ini = file("machine.ini", include_str!("interpreters/linuxcnc.ini"));
    let tools = file(
        "tool.tbl",
        &format!(
            "T1 P1 Z{} D{COMP_DIAMETER}\nT2 P2 Z{} D5\nT3 P3 Z{} D6\n",
            LENGTHS[0], LENGTHS[1], LENGTHS[2]
        ),
    );
    // G28 and G30 at machine zero; G54, G55 and G56 below it.
    let mut vars = String::new();
    for first in [5161, 5181] {
        for k in 0..3 {
            vars.push_str(&format!("{} 0\n", first + k));
        }
    }
    vars.push_str("5220 1\n");
    for first in [5221, 5241, 5261] {
        vars.push_str(&format!(
            "{first} 0\n{} 0\n{} {OFFSET_Z}\n",
            first + 1,
            first + 2
        ));
    }
    let vars = file("rs274.var", &vars);
    let program = file("program.ngc", program);
    let mut c = Command::new(variable("FLUUT_RS274"));
    c.arg("-g")
        .arg("-i")
        .arg(ini)
        .arg("-t")
        .arg(tools)
        .arg("-v")
        .arg(vars)
        .arg(program)
        .current_dir(dir)
        .stdin(Stdio::null());
    trace::parse_rs274(&output(c)?)
}

/// What a sender would send before the program: the same stored positions as
/// for `rs274`, and on grblHAL what the post's header asks of the machine.
fn preamble(interpreter: Interpreter) -> String {
    let mut s = String::new();
    if interpreter == Interpreter::GrblHal4 {
        s.push_str("$376=1\n");
    }
    for p in 1..=3 {
        s.push_str(&format!("G10 L2 P{p} X0 Y0 Z{OFFSET_Z}\n"));
    }
    s
}

fn run(interpreter: Interpreter, program: &str) -> Result<Vec<Event>, String> {
    let dir = scratch();
    let events = match interpreter {
        Interpreter::Rs274 => rs274(&dir, program),
        _ => {
            let text = preamble(interpreter) + program;
            let file = dir.join("program.nc");
            std::fs::write(&file, text).unwrap();
            let mut c = match interpreter {
                Interpreter::Grbl => {
                    let mut c = Command::new(variable("FLUUT_GRBL"));
                    c.stdin(std::fs::File::open(&file).unwrap());
                    c
                }
                i => {
                    let name = if i == Interpreter::GrblHal4 {
                        "FLUUT_GRBLHAL4"
                    } else {
                        "FLUUT_GRBLHAL3"
                    };
                    let mut c = Command::new(variable(name));
                    c.arg(&file).stdin(Stdio::null());
                    c
                }
            };
            c.current_dir(&dir);
            output(c).and_then(|t| trace::parse_harness(&t))
        }
    };
    let _ = std::fs::remove_dir_all(&dir);
    events
}

fn all_pass(cases: &[Case]) {
    let mut failures = Vec::new();
    for case in cases {
        let (files, job) = case.posted();
        if let Err(e) = case.check(&files, &job) {
            failures.push(format!("{}: {e}", case.name()));
        }
    }
    assert!(
        failures.is_empty(),
        "{} of {} cases failed:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n\n")
    );
}

/// Every program broken by one of `breaks` (what, from, to) is refused, and
/// the whole one is not.
fn breaks_are_refused(case: Case, breaks: &[(&str, &str, &str)]) {
    let (files, job) = case.posted();
    case.check(&files, &job)
        .unwrap_or_else(|e| panic!("the whole program: {}: {e}", case.name()));
    let mut passed = Vec::new();
    for (what, from, to) in breaks {
        assert!(
            files[0].contains(from),
            "{what}: no {from:?} in the program"
        );
        let mut broken = files.clone();
        broken[0] = broken[0].replacen(from, to, 1);
        match case.check(&broken, &job) {
            Ok(()) => passed.push(*what),
            Err(e) => println!(
                "refused, as it should be: {what}: {}",
                e.lines().next().unwrap_or("")
            ),
        }
    }
    assert!(
        passed.is_empty(),
        "{}: the check let these broken programs through: {passed:?}",
        case.name()
    );
}

const STYLES: [Style; 4] = [
    Style::M6ToolTable,
    Style::M6TouchOff,
    Style::Pause,
    Style::OneFilePerTool,
];

#[test]
#[ignore = "needs rs274; run by the CI job interpreters"]
fn linuxcnc_family_in_rs274() {
    let mut cases = Vec::new();
    for post in [
        "fluut/gcode",
        "fluut/linuxcnc",
        "fluut/linuxcnc-4x",
        "fluut/pathpilot",
        "fluut/pathpilot-4x",
    ] {
        for inch in [false, true] {
            for style in STYLES {
                cases.extend(Case::new(Interpreter::Rs274, post, inch, style).both());
            }
        }
    }
    for post in ["fluut/linuxcnc-4x", "fluut/pathpilot-4x"] {
        for inch in [false, true] {
            cases.push(Case {
                reversed: true,
                ..Case::new(Interpreter::Rs274, post, inch, Style::M6ToolTable)
            });
        }
    }
    all_pass(&cases);
}

#[test]
#[ignore = "needs rs274; run by the CI job interpreters"]
fn linuxcnc_family_taps_and_cycle_options_in_rs274() {
    let mut cases = Vec::new();
    for inch in [false, true] {
        for post in ["fluut/linuxcnc", "fluut/pathpilot"] {
            for extra in ["", "[options.tapping]\nvalue = 'rigid'"] {
                cases.push(Case {
                    tap: true,
                    extra,
                    ..Case::new(Interpreter::Rs274, post, inch, Style::M6ToolTable)
                });
            }
        }
        cases.push(Case {
            extra: "[options.cycle_return]\nvalue = 'initial'",
            ..Case::new(
                Interpreter::Rs274,
                "fluut/linuxcnc",
                inch,
                Style::M6ToolTable,
            )
        });
    }
    all_pass(&cases);
}

#[test]
#[ignore = "needs the Grbl checker; run by the CI job interpreters"]
fn grbl() {
    let mut cases = Vec::new();
    for inch in [false, true] {
        for style in [Style::Pause, Style::OneFilePerTool] {
            cases.extend(Case::new(Interpreter::Grbl, "fluut/grbl", inch, style).both());
        }
    }
    all_pass(&cases);
}

#[test]
#[ignore = "needs the grblHAL checker; run by the CI job interpreters"]
fn grblhal() {
    let mut cases = Vec::new();
    for (interpreter, post) in [
        (Interpreter::GrblHal3, "fluut/grblhal"),
        (Interpreter::GrblHal4, "fluut/grblhal-4x"),
    ] {
        for inch in [false, true] {
            for style in [Style::M6TouchOff, Style::Pause, Style::OneFilePerTool] {
                cases.extend(Case::new(interpreter, post, inch, style).both());
            }
        }
    }
    cases.push(Case {
        reversed: true,
        ..Case::new(
            Interpreter::GrblHal4,
            "fluut/grblhal-4x",
            false,
            Style::M6TouchOff,
        )
    });
    all_pass(&cases);
}

/// The golden programs of the `sheet` project of `fluut-cli`: a sheet of
/// 6 mm with Z zero on its top, and with Z zero on the table.
const SHEET_TOP: &str = include_str!("../../fluut-cli/tests/golden/sheet-linuxcnc.ngc");
const SHEET_TABLE: &str = include_str!("../../fluut-cli/tests/golden/sheet-table-linuxcnc.ngc");
/// Its thickness, and how far it may be cut below, mm.
const SHEET: (f64, f64) = (6.0, 0.2);

/// The places that the tool goes to, one list of points for each move, without
/// the place where the move starts. Whether it cuts is told with it.
fn places(events: &[Event]) -> Vec<(bool, Vec<trace::Pos>)> {
    let moves = events.iter().filter_map(|e| match e {
        Event::Move { path, feed, .. } => Some((feed.is_some(), path[1..].to_vec())),
        _ => None,
    });
    moves.collect()
}

/// Do the two programs of one sheet do the same on it? `top` counts from the
/// top of the sheet, `table` from the table, and neither goes lower than
/// allowed.
fn same_on_the_sheet(top: &[Event], table: &[Event]) -> Result<(), String> {
    let (a, b) = (places(top), places(table));
    if a.len() != b.len() || a.len() < 20 {
        return Err(format!("{} moves and {}", a.len(), b.len()));
    }
    let (thick, below) = SHEET;
    for (k, ((cut, p), (cut2, q))) in a.iter().zip(&b).enumerate() {
        if cut != cut2 || p.len() != q.len() {
            return Err(format!("move {k} is not the same kind of move"));
        }
        for (p, q) in p.iter().zip(q) {
            let q = [q[0], q[1], q[2] - thick, q[3]];
            if p.iter().zip(&q).any(|(u, v)| (u - v).abs() > 2e-3) {
                return Err(format!(
                    "move {k}: {p:?} from the top, {q:?} from the table"
                ));
            }
            if p[2] < -thick - below - 2e-3 {
                return Err(format!("move {k} goes down to {}", p[2]));
            }
        }
    }
    let low = a.iter().flat_map(|m| &m.1).map(|p| p[2]);
    let low = low.fold(f64::INFINITY, f64::min);
    if (low + thick + below).abs() > 2e-3 {
        return Err(format!("the cut-out ends at {low}"));
    }
    Ok(())
}

#[test]
#[ignore = "needs rs274; run by the CI job interpreters"]
fn a_sheet_from_its_top_and_from_the_table_in_rs274() {
    let read = |p: &str| run(Interpreter::Rs274, p).unwrap();
    let (top, table) = (read(SHEET_TOP), read(SHEET_TABLE));
    same_on_the_sheet(&top, &table).unwrap();
    // A mix-up of the two is seen.
    assert!(same_on_the_sheet(&top, &top).is_err());
    assert!(same_on_the_sheet(&table, &top).is_err());
}

/// The check of the two sheets itself, on ways written by hand.
#[test]
fn a_sheet_with_the_wrong_zero_is_refused() {
    let way = |up: f64, low: f64| {
        let mut s = String::from("@ M r 0 0 9 0 0 1 1000 0 0 1 0\n");
        for k in 0..30 {
            s.push_str(&format!(
                "@ M f {k} 0 {:.3} 0 600 1 1000 0 0 1 0\n",
                up - f64::from(k) / 29.0 * low
            ));
        }
        trace::parse_harness(&(s + "@ E 0 0 0\n")).unwrap()
    };
    let top = way(0.0, 6.2);
    let first = |e: &[Event]| places(e)[0].1.clone();
    assert_eq!(first(&top), first(&top));
    let shifted = |up: f64, low: f64| {
        let mut t = way(up, low);
        if let Event::Move { path, .. } = &mut t[0] {
            path.iter_mut().for_each(|p| p[2] = 9.0 + up);
        }
        t
    };
    same_on_the_sheet(&top, &shifted(6.0, 6.2)).unwrap();
    assert!(same_on_the_sheet(&top, &shifted(0.0, 6.2)).is_err());
    assert!(same_on_the_sheet(&top, &shifted(6.0, 6.3)).is_err());
    // Both too deep.
    assert!(same_on_the_sheet(&way(0.0, 6.3), &shifted(6.0, 6.3)).is_err());
}

/// The full circle of the reference suite, on the way at Z-2.
const CIRCLE: &str = "G2 X25 Y14.825 I5 J0";

#[test]
#[ignore = "needs rs274; run by the CI job interpreters"]
fn rs274_refuses_broken_programs() {
    let case = Case::new(
        Interpreter::Rs274,
        "fluut/linuxcnc-4x",
        false,
        Style::M6ToolTable,
    );
    breaks_are_refused(
        case,
        &[
            (
                "an arc centre 0.02 mm off",
                CIRCLE,
                "G2 X25 Y14.825 I5.02 J0",
            ),
            ("an arc the other way", CIRCLE, "G3 X25 Y14.825 I5 J0"),
            (
                "an arc in the wrong plane",
                CIRCLE,
                "G18 G2 X25 Z-2 I5 K0\nG17",
            ),
            ("the wrong sign of A", "G0 A90", "G0 A-90"),
            ("another tool's length", "G43 H1", "G43 H2"),
            ("no tool length", "G43 H2", "G49"),
            ("inches for mm", "G21", "G20"),
            ("a wrong feed", "F1200", "F1220"),
            ("the spindle backwards", "M3", "M4"),
            ("mist for flood", "M8", "M7"),
            ("the wrong work offset", "G55", "G54"),
            ("deeper pecks", "Q2.5", "Q3"),
            ("a hole too deep", "Z-6 R2 F150", "Z-6.1 R2 F150"),
            ("a long dwell", "P0.5", "P5"),
            ("a rotary feed", "G1 A90 F63.7", "G1 A90 F83.7"),
            ("a low rapid", "G0 X30 Y0\n", "G0 Z-2\nG0 X30 Y0\n"),
            ("a cut left out", "G1 Y10\n", ""),
            ("the compensation on the other side", "G41 D1", "G42 D1"),
            (
                "the compensation ended before the tool is up",
                "G0 Z5\nG40\n",
                "G40\nG0 Z5\n",
            ),
            ("a dwell left out", "G4 P2\n", ""),
            (
                "the first move across and down in one",
                "G53 G0 Z0\nG0 X50 Y0\nG0 Z25\n",
                "G0 X50 Y0 Z25\n",
            ),
        ],
    );
}

#[test]
#[ignore = "needs the Grbl checker; run by the CI job interpreters"]
fn grbl_refuses_broken_programs() {
    breaks_are_refused(
        Case::new(Interpreter::Grbl, "fluut/grbl", false, Style::Pause),
        &[
            (
                "an arc centre 0.02 mm off",
                CIRCLE,
                "G2 X25 Y14.825 I5.02 J0",
            ),
            ("an arc the other way", CIRCLE, "G3 X25 Y14.825 I5 J0"),
            (
                "an arc in the wrong plane",
                CIRCLE,
                "G18 G2 X25 Z-2 I5 K0\nG17",
            ),
            ("inches for mm", "G21", "G20"),
            ("a wrong feed", "F1200", "F1220"),
            ("the spindle backwards", "M3", "M4"),
            ("the spindle left on at the tool change", "M5\n", ""),
            (
                "the first move across and down in one",
                "G53 G0 Z0\nG0 X50 Y0\nG0 Z25\n",
                "G0 X50 Y0 Z25\n",
            ),
            ("a cut left out", "G1 Y10\n", ""),
        ],
    );
}

#[test]
#[ignore = "needs the grblHAL checker; run by the CI job interpreters"]
fn grblhal_refuses_broken_programs() {
    breaks_are_refused(
        Case::new(
            Interpreter::GrblHal4,
            "fluut/grblhal-4x",
            false,
            Style::M6TouchOff,
        ),
        &[
            (
                "an arc centre 0.02 mm off",
                CIRCLE,
                "G2 X25 Y14.825 I5.02 J0",
            ),
            ("an arc the other way", CIRCLE, "G3 X25 Y14.825 I5 J0"),
            (
                "an arc in the wrong plane",
                CIRCLE,
                "G18 G2 X25 Z-2 I5 K0\nG17",
            ),
            ("the wrong sign of A", "G0 A90", "G0 A-90"),
            ("inches for mm", "G21", "G20"),
            ("the wrong work offset", "G55", "G54"),
            ("a hole too deep", "Z-6 R2 F150", "Z-6.1 R2 F150"),
            ("a rotary feed", "G1 A90 F63.7", "G1 A90 F83.7"),
        ],
    );
}

// The checker itself, on traces written by hand: these run everywhere.

/// A program that cuts a quarter circle of 5 mm about (5, 0), in the lines
/// the harnesses write, with the arc as `points` straight moves.
fn quarter(centre_x: f64, clockwise: bool, points: usize) -> String {
    let mut s = String::from("@ M r 0 0 0 0 0 1 1000 0 0 1 0\n");
    let quarter = std::f64::consts::FRAC_PI_2;
    for k in 1..=points {
        let turn = quarter * k as f64 / points as f64;
        let turn = if clockwise { -turn } else { turn };
        let angle = std::f64::consts::PI + turn;
        s.push_str(&format!(
            "@ M f {:.6} {:.6} 0 0 600 1 1000 0 0 1 0\n",
            centre_x + centre_x * libm::cos(angle),
            centre_x * libm::sin(angle),
        ));
    }
    s + "@ E 0 0 0\n"
}

fn quarter_items() -> Vec<expected::Item> {
    let path = (0..=360)
        .map(|k| {
            let a = std::f64::consts::PI - std::f64::consts::FRAC_PI_2 * f64::from(k) / 360.0;
            [5.0 + 5.0 * libm::cos(a), 5.0 * libm::sin(a), 0.0, 0.0]
        })
        .collect();
    vec![
        expected::Item::Rapid {
            to: [0.0, 0.0, 0.0, 0.0],
        },
        expected::Item::Cut {
            path,
            feed: 600.0,
            radius: 0.0,
            want: expected::Want {
                rpm: 1000.0,
                flood: false,
                mist: false,
                offset: 1,
                tool: 1,
            },
        },
    ]
}

fn rules() -> Rules {
    Case::new(Interpreter::Grbl, "fluut/grbl", false, Style::Pause).rules()
}

fn quarter_passes(trace: &str) -> Result<(), String> {
    compare(&quarter_items(), &trace::parse_harness(trace)?, rules())
}

#[test]
fn a_way_along_the_arc_passes() {
    quarter_passes(&quarter(5.0, true, 60)).unwrap();
}

#[test]
fn a_wrong_way_is_refused() {
    for (what, trace) in [
        ("centre", quarter(5.02, true, 60)),
        ("direction", quarter(5.0, false, 60)),
        ("a chord for the arc", quarter(5.0, true, 1)),
        (
            "stops short",
            quarter(5.0, true, 60).replace(" 5.000000 0 0 600", " 4.9 0 0 600"),
        ),
        (
            "feed",
            quarter(5.0, true, 60).replace("0 0 600 1", "0 0 650 1"),
        ),
        (
            "spindle",
            quarter(5.0, true, 60).replace("600 1 1000", "600 0 1000"),
        ),
        ("no end", quarter(5.0, true, 60).replace("@ E 0 0 0\n", "")),
        (
            "refused line",
            "@ X 33\n".to_owned() + &quarter(5.0, true, 60),
        ),
        // From where the operator left the tool, across and down in one.
        (
            "across before up",
            quarter(5.0, true, 60).replacen(
                "r 0 0 0",
                "r 3 0 9 0 0 1 1000 0 0 1 0\n@ M r 0 0 0",
                1,
            ),
        ),
    ] {
        assert!(quarter_passes(&trace).is_err(), "{what} passed:\n{trace}");
    }
}

/// The canonical calls of `rs274`, written as it prints them: units, planes,
/// arcs in the axes of their plane, and the tool length offset.
#[test]
fn the_calls_of_rs274_are_read() {
    let call = |n: u32, c: &str| format!("{n:5} N..... {c}\n");
    let calls = [
        "USE_LENGTH_UNITS(CANON_UNITS_INCHES)",
        "SET_G5X_OFFSET(1, 0.0000, 0.0000, -2.0000, 0.0000, 0.0000, 0.0000)",
        "CHANGE_TOOL(2)",
        "USE_TOOL_LENGTH_OFFSET(0.0000 0.0000 1.0000, 0.0000 0.0000 0.0000, 0.0000 0.0000 0.0000)",
        "STRAIGHT_TRAVERSE(1.0000, 0.0000, 0.0000, 0.0000, 0.0000, 0.0000)",
        "SET_FEED_RATE(10.0000)",
        "SELECT_PLANE(CANON_PLANE_XZ)",
        "ARC_FEED(1.0000, 0.0000, 0.0000, 0.0000, -1, 0.0000, 0.0000, 0.0000, 0.0000)",
        "PROGRAM_END()",
    ];
    let text: String = calls.iter().zip(1..).map(|(c, n)| call(n, c)).collect();
    let events = trace::parse_rs274(&text).unwrap();
    let Event::Move {
        path,
        feed: Some(f),
        state,
    } = &events[1]
    else {
        panic!("{events:?}");
    };
    // Clockwise in (Z, X) from X1 Z0 to Z1 X0 is a quarter.
    let end = path[path.len() - 1];
    assert!(
        end[0].abs() < 1e-9 && (end[2] - 25.4).abs() < 1e-9,
        "{end:?}"
    );
    let middle = path[path.len() / 2];
    assert!(middle[0] > 0.0 && middle[2] > 0.0, "{middle:?}");
    assert_eq!(*f, trace::Feed::PerMin(254.0));
    assert_eq!((state.tool, state.tlo), (2, 25.4));
    // Anything else the interpreter says is an error.
    let bad = text.replace("    9 N..... PROGRAM_END()", "Radius to end of arc differs");
    assert!(trace::parse_rs274(&bad).unwrap_err().contains("Radius"));
}
