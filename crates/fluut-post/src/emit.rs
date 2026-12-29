// SPDX-License-Identifier: MIT OR Apache-2.0

//! The G-code emitter (spec 05 §5.6, D10 §4).
//!
//! Walks Setups, Toolpaths, passes and segments in order, fires the block for
//! each event, and renders block lines: words are formatted per their
//! `[words.*]` entry and suppressed when `when = "changed"` and unchanged;
//! built-in placeholders use the default format.
//!
//! The header sees the values of the program's first Setup and toolpath
//! (tool, spindle speed, feeds, names), so a post can write the first tool
//! there; `[N]` is the program's line number; `[ZH]` is the highest safe Z of
//! the program, never the work zero (spec 05 §5.4.2).
//!
//! Safety rule: after any non-motion block writes a line (tool change, setup
//! start, …), the emitter forgets the last emitted axis words and motion code.
//! Such blocks may move the machine (e.g. `G53 G0 Z0`), so the next move
//! writes every axis in full.

use crate::arcs::{self, Plane, corrected_centre, principal_plane, radius_error, split};
use crate::capability::{Capability, Fallbacks, PostWarning, Reason, WarningKind};
use crate::dialect::{Checker, Fault, codes_in};
use crate::expr::{Context, Value};
use crate::format::{format_number, round_dec};
use crate::job::{Approach, Coolant, PostJob, RotaryLetter, SetupJob, SetupKind, ToolpathJob};
use crate::options::OptionValue;
use crate::post::{
    ArcPlane, BLEND_TOLERANCE, BlendTolerance, CYCLE_RETURN, CentreMode, CommentStyle, CoolantKind,
    CycleName, CycleReturn, G28Meaning, LengthMethod, O_NUMBER, OptionalStopMethod, PATH_CONTROL,
    ParkMethod, RotaryMethod, SPINDLE_START_DELAY, TapFeed, When, WordFmt,
};
use crate::template::{CompiledLine, CompiledPost, Tok};
use crate::text::{self, Context as Place, USER_TEXT};
use fluut_geom::{Aabb3, Point3};
use fluut_model::machine::ToolChangeStyle;
use fluut_path::{
    AxisPos, CompSide, CycleKind, CycleParams, FeedRef, MarkerKind, Motion, MotionInfo, Segment,
    ToolpathResult, linearize, turned_length,
};
use std::borrow::Cow;
use std::collections::BTreeMap;

#[cfg(test)]
mod tests;

/// Retract between pecks when expanding peck and chip-break cycles, mm
/// (capped at half the peck depth).
const PECK_GAP: f64 = 0.5;

/// How far a tap may be from its thread at the bottom of the hole because
/// of the rounding of its feed or pitch, mm: those words get the decimals
/// that keep within it (#86).
const TAP_TOLERANCE: f64 = 0.005;

/// Two heights or points closer than this are the same, mm.
const SAME: f64 = 1e-6;

/// Words forgotten after a non-motion block (see module docs).
const POSITION_WORDS: [&str; 9] = ["X", "Y", "Z", "A", "B", "C", "I", "J", "K"];

/// One output line that came from a segment (D10 §4.7), for the Post-tab
/// preview.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct LineMapEntry {
    pub file: usize,
    /// 0-based line index in the file.
    pub line: usize,
    pub setup: usize,
    pub toolpath: usize,
    pub pass: usize,
    pub segment: usize,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PostOutput {
    pub files: Vec<String>,
    pub line_map: Vec<LineMapEntry>,
    /// One warning per kind (issue #78): the post definition's own warnings
    /// first, then every fallback that changed what the machine does.
    pub warnings: Vec<PostWarning>,
}

#[derive(Clone, PartialEq, Debug, thiserror::Error)]
pub enum EmitError {
    /// A capability whose fallback is to refuse (`capability.rs`). A
    /// refusal of the Setup itself (its work offset) names no toolpath.
    #[error("{}: cannot post: {what}", place(Some(setup), toolpath.as_deref()))]
    Refused {
        setup: String,
        toolpath: Option<String>,
        capability: Capability,
        what: String,
    },
    /// Lines hold codes, words or forms the post's controller does not
    /// accept (issue #87, `dialect.rs`): every such line, by reason.
    #[error("{0}")]
    Dialect(Box<DialectError>),
    /// Two different tools of the program have the same number (issue
    /// #167). A tool change is written where the number changes, so the one
    /// would cut with the other in the spindle.
    #[error("{0}")]
    ToolNumber(Box<SharedNumber>),
    /// A tool has no number (issue #196). `T0` is an empty spindle on some
    /// controllers, and `H0` is no tool length.
    #[error(
        "{}: cannot post: the tool \"{tool}\" has no number, so the program cannot name it to \
         the machine or to you; give it a number from 1 in its tool library",
        place(Some(setup), Some(toolpath))
    )]
    NoToolNumber {
        setup: String,
        toolpath: String,
        tool: String,
    },
}

/// Two tools of a program with one number, each with the first toolpath
/// that uses it.
#[derive(Clone, PartialEq, Debug)]
pub struct SharedNumber {
    pub number: u32,
    /// (tool, Setup, toolpath) by name.
    pub tools: [(String, String, String); 2],
}

impl std::fmt::Display for SharedNumber {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [a, b] = &self.tools;
        write!(
            f,
            "cannot post: two tools have the number T{}: \"{}\" ({}) and \"{}\" ({}). The \
             program would go from the one to the other without a tool change; give one of them \
             another number in its tool library",
            self.number,
            a.0,
            place(Some(&a.1), Some(&a.2)),
            b.0,
            place(Some(&b.1), Some(&b.2)),
        )
    }
}

/// The first two different tools of `job` with one number (#167).
fn shared_number(job: &PostJob) -> Option<SharedNumber> {
    let mut seen: BTreeMap<u32, (&SetupJob, &ToolpathJob)> = BTreeMap::new();
    for s in &job.setups {
        for t in s.toolpaths.iter().filter(|t| moves(t)) {
            let (s0, t0) = *seen.entry(t.tool.number).or_insert((s, t));
            if t0.tool != t.tool {
                return Some(SharedNumber {
                    number: t.tool.number,
                    tools: [(s0, t0), (s, t)]
                        .map(|(s, t)| (t.tool.name.clone(), s.name.clone(), t.name.clone())),
                });
            }
        }
    }
    None
}

/// The error of the first tool of `job` without a number (#196).
fn no_number(job: &PostJob) -> Option<EmitError> {
    let all = job.setups.iter();
    let mut all = all.flat_map(|s| s.toolpaths.iter().map(move |t| (s, t)));
    let (s, t) = all.find(|(_, t)| moves(t) && t.tool.number == 0)?;
    Some(EmitError::NoToolNumber {
        setup: s.name.clone(),
        toolpath: t.name.clone(),
        tool: t.tool.name.clone(),
    })
}

/// Whether a toolpath with this result moves the tool. One that does not, of
/// markers only or with nothing left to cut, has no tool in the program: the
/// post writes no tool change for it, and the tool before it stays in the
/// spindle. Whoever asks which tool that is asks here too (#224).
pub fn moves_tool(result: &ToolpathResult) -> bool {
    result.segments().any(|g| g.start().is_some())
}

fn moves(t: &ToolpathJob) -> bool {
    moves_tool(&t.result)
}

/// The most lines listed for one reason; the rest are counted.
pub const DIALECT_LINES_LISTED: usize = 10;

/// Every line the dialect check rejected, grouped by reason in the order
/// each reason first happened (issue #87). No file is written.
#[derive(Clone, PartialEq, Debug)]
pub struct DialectError {
    pub groups: Vec<DialectGroup>,
}

/// The lines rejected for one reason.
#[derive(Clone, PartialEq, Debug)]
pub struct DialectGroup {
    /// The reason, which names the code, word or form at fault.
    pub why: String,
    /// The first lines, at most [`DIALECT_LINES_LISTED`].
    pub lines: Vec<DialectLine>,
    /// How many lines in all.
    pub count: usize,
}

/// One rejected line and where it is.
#[derive(Clone, PartialEq, Debug)]
pub struct DialectLine {
    /// The Setup and toolpath being written, where the line is in one.
    pub setup: Option<String>,
    pub toolpath: Option<String>,
    /// The file of the program, from 0, and the line in it, from 1.
    pub file: usize,
    pub line: usize,
    /// The line as it would have been written.
    pub text: String,
}

impl DialectError {
    /// How many lines were rejected.
    pub fn line_count(&self) -> usize {
        self.groups.iter().map(|g| g.count).sum()
    }

    /// Adds a rejected line.
    fn add(&mut self, why: String, line: DialectLine) {
        let i = match self.groups.iter().position(|g| g.why == why) {
            Some(i) => i,
            None => {
                self.groups.push(DialectGroup {
                    why,
                    lines: Vec::new(),
                    count: 0,
                });
                self.groups.len() - 1
            }
        };
        let g = &mut self.groups[i];
        g.count += 1;
        if g.lines.len() < DIALECT_LINES_LISTED {
            g.lines.push(line);
        }
    }
}

impl DialectGroup {
    /// The reason and how many lines: `the controller does not accept
    /// G59.1: … (2 lines)`.
    pub fn summary(&self) -> String {
        format!(
            "{} ({} {})",
            self.why,
            self.count,
            if self.count == 1 { "line" } else { "lines" }
        )
    }

    /// One entry per listed line, `Setup "Top", toolpath "Pocket": line 9:
    /// G59.1`, then `and 3 more lines` when more were rejected.
    pub fn details(&self) -> Vec<String> {
        let mut out: Vec<String> = self.lines.iter().map(ToString::to_string).collect();
        let more = self.count - self.lines.len();
        if more > 0 {
            out.push(format!(
                "and {more} more {}",
                if more == 1 { "line" } else { "lines" }
            ));
        }
        out
    }
}

/// Each reason on a line of its own, `cannot post: <summary>`, with its
/// lines below, indented.
impl std::fmt::Display for DialectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (i, g) in self.groups.iter().enumerate() {
            if i > 0 {
                f.write_str("\n")?;
            }
            write!(f, "cannot post: {}", g.summary())?;
            for d in g.details() {
                write!(f, "\n  {d}")?;
            }
        }
        Ok(())
    }
}

impl std::error::Error for DialectError {}

impl std::fmt::Display for DialectLine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}: line {}: {}",
            place(self.setup.as_deref(), self.toolpath.as_deref()),
            line_ref(self.file, self.line),
            self.text
        )
    }
}

/// Where a line is: `Setup "Top", toolpath "Pocket"`, `Setup "Top"`, or
/// the program's own lines (header, footer).
fn place(setup: Option<&str>, toolpath: Option<&str>) -> String {
    match (setup, toolpath) {
        (Some(s), Some(t)) => format!("Setup \"{s}\", toolpath \"{t}\""),
        (Some(s), None) => format!("Setup \"{s}\""),
        _ => "The program".to_owned(),
    }
}

/// `14`, or `14 of file 2` after the first file.
fn line_ref(file: usize, line: usize) -> String {
    if file == 0 {
        line.to_string()
    } else {
        format!("{line} of file {}", file + 1)
    }
}

/// Why a segment cannot be posted.
#[derive(Clone, PartialEq, Debug)]
struct Refusal {
    capability: Capability,
    what: Cow<'static, str>,
}

/// The smallest sweep an arc in the R form is split into: 5 degrees. Where
/// that does not meet the tolerance, smaller parts would be no more than
/// lines.
const R_SMALLEST_SWEEP: f64 = std::f64::consts::PI / 36.0;

fn refuse(capability: Capability, what: impl Into<Cow<'static, str>>) -> Refusal {
    Refusal {
        capability,
        what: what.into(),
    }
}

/// How the tool's length is set at a tool change (#81).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum LengthAtChange {
    /// The engine writes the `tool_length` block (`G43 H`) after the
    /// change: the controller applies the length stored in its tool table.
    Offset,
    /// Nothing is written: the operator's touch off, a re-probe or the
    /// controller itself sets it.
    Operator,
}

#[derive(Clone, PartialEq, Debug)]
enum Val {
    Num(f64),
    Text(String),
}

/// Posts `job` with `post`.
pub fn post(job: &PostJob, post: &CompiledPost) -> Result<PostOutput, EmitError> {
    if let Some(e) = no_number(job) {
        return Err(e);
    }
    if let Some(s) = shared_number(job) {
        return Err(EmitError::ToolNumber(Box::new(s)));
    }
    let mut e = Emitter::new(job, post);
    // A refusal stops the emitter, so the lines after it are not checked:
    // it comes first. Otherwise every line the controller does not accept
    // is reported (#87).
    e.run()?;
    if !e.rejected.groups.is_empty() {
        return Err(EmitError::Dialect(Box::new(std::mem::replace(
            &mut e.rejected,
            DialectError { groups: Vec::new() },
        ))));
    }
    Ok(e.finish())
}

/// Whether the rotary axis is held by its clamp. Each file is a program of
/// its own, so at its start that is not known.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Clamp {
    Unknown,
    On,
    Off,
}

/// What the program knows of the place of the tool (#170).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Standing {
    /// Nothing: at the start of a file, and after a tool change or a stop,
    /// where the operator or the changer moves it.
    Unknown,
    /// It is above everything, at X and Y that may be anywhere.
    Up,
    /// Where the last move took it.
    Known,
}

/// What a safe retract is for.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Retract {
    /// The pause for a tool change.
    Pause,
    /// The way to a Setup with another work offset.
    Setup,
    /// The end of the program.
    End,
}

impl Retract {
    /// Why it goes to a height in work coordinates (a catalogue id): the
    /// post has no `G53`, or the machine is not homed.
    fn reason(self, homed: bool) -> &'static str {
        match (self, homed) {
            (Retract::Pause, true) => "post-reason-retract-pause",
            (Retract::Setup, true) => "post-reason-retract-setup",
            (Retract::End, true) => "post-reason-retract-end",
            (Retract::Pause, false) => "post-reason-retract-pause-not-homed",
            (Retract::Setup, false) => "post-reason-retract-setup-not-homed",
            (Retract::End, false) => "post-reason-retract-end-not-homed",
        }
    }

    /// Why the machine does not park after it.
    fn no_park(self, homed: bool) -> &'static str {
        match (self, homed) {
            (Retract::End, true) => "post-reason-park-end",
            (_, true) => "post-reason-park-pause",
            (Retract::End, false) => "post-reason-park-end-not-homed",
            (_, false) => "post-reason-park-pause-not-homed",
        }
    }
}

/// The first code of `text` that moves in machine coordinates or to a
/// position stored in them, outside its comments (#172).
fn machine_move(text: &str) -> Option<String> {
    // Most lines have none of these digits.
    if !["28", "30", "53"].iter().any(|d| text.contains(d)) {
        return None;
    }
    let code = text.split(';').next().unwrap_or_default();
    codes_in(code)
        .into_iter()
        .find(|c| matches!(c.as_str(), "G53" | "G28" | "G30"))
}

/// A finished file, before the comments that go to its top.
struct FileLines {
    lines: Vec<String>,
    /// Where those comments go.
    top: usize,
    /// It moves in machine coordinates.
    homed: bool,
}

struct Emitter<'a> {
    cp: &'a CompiledPost,
    job: &'a PostJob,
    eol: &'static str,
    /// Factor from mm to output units.
    unit: f64,
    lines: Vec<String>,
    line_map: Vec<LineMapEntry>,
    /// Fallbacks that change what the machine does, for the warnings.
    fallbacks: Fallbacks,
    /// (Setup, toolpath) being written, for the fallbacks.
    in_toolpath: Option<(usize, usize)>,
    line_no: u64,
    /// Last emitted text per word key, for `when = "changed"`.
    last_word: BTreeMap<String, String>,
    /// Motion code (`G0`…`G3`) last written.
    motion_code: Option<String>,
    prev_event: Option<String>,
    tool: Option<u32>,
    spindle: Option<f64>,
    coolant: Coolant,
    feed: Option<f64>,
    /// Values valid for the current Setup and Toolpath.
    base: BTreeMap<&'static str, Val>,
    /// Values for the current event only.
    event: BTreeMap<&'static str, Val>,
    cx: BTreeMap<String, Value>,
    /// (setup, toolpath, pass, segment) of the segment being written.
    at: Option<(usize, usize, usize, usize)>,
    /// Rounded value last written per position word, in output units: the
    /// controller's idea of where the tool is (spec 05 §5.8).
    emitted: BTreeMap<String, f64>,
    /// Decimals raised for this event's words (arc centre correction).
    dec_override: BTreeMap<&'static str, u32>,
    /// The clamp of the rotary axis (#69), as far as this file knows.
    clamp: Clamp,
    /// The toolpath being written cuts while the axis turns: the axis stays
    /// free until its end.
    cuts_turning: bool,
    /// The rotary angles of the last move of this file, in path degrees.
    turned_to: Option<[Option<f64>; 2]>,
    /// A motion line has been written: the tool is no longer where the
    /// program started.
    moved: bool,
    /// Whole turns, in degrees, that every written angle of the rotary axis
    /// is moved by from its angle in the path (#120). Only an axis that
    /// takes the nearest angle has one: a rapid that turns it takes the
    /// turn of the next angle that is the nearest to where the axis is,
    /// and the moves after it keep that turn. Stays through the files of a
    /// program, as the axis does.
    wind: f64,
    /// The angle of the rotary axis as last written, in the program's own
    /// terms. Where the axis stands: a file does not reset it.
    a_at: Option<f64>,
    /// A stop may have stopped the spindle too (`restart_after_stop`): it
    /// starts again before the next move, or not at all where the program
    /// switches it off first.
    spindle_stopped: bool,
    /// G93 in effect (spec 05 §5.7).
    inverse_time: bool,
    /// Parameters of the canned cycle in effect, and its last hole.
    cycle_open: Option<CycleParams>,
    cycle_hole: Option<AxisPos>,
    /// The height that cycle returns to after each hole: its R plane (G99),
    /// or the height it started from (G98).
    cycle_level: f64,
    /// G95 in effect, for a tap.
    per_revolution: bool,
    /// The cycle that comes straight after the segment being written.
    next_cycle: Option<(AxisPos, CycleParams)>,
    /// The rapid down to that cycle's R plane was left to the cycle.
    descent_left: bool,
    /// Where the last move took the tool; unknown after a block, which may
    /// move the machine.
    last_pos: Option<AxisPos>,
    /// Rapid links between holes held back while a cycle is in effect. The
    /// next `cycle_point` makes them unnecessary when they run straight at
    /// the R plane, as the controller moves (#99); else they are written.
    pending_links: Vec<AxisPos>,
    comp: Option<CompSide>,
    /// Finished files, when output is split.
    files: Vec<FileLines>,
    /// In the current file: where the comments of its top go, and whether
    /// it moves in machine coordinates (#172).
    top: usize,
    homed: bool,
    /// Bytes in the current file.
    bytes: u64,
    /// How tools are changed (#80): the machine's style.
    style: ToolChangeStyle,
    /// Name of the tool in the spindle.
    tool_name: String,
    /// The tool before it, for the start of a file of its own.
    prev_tool: Option<(u32, String)>,
    /// Which tool of the program is in the spindle, from 1, and how many
    /// tool runs the program has.
    tool_no: usize,
    tool_runs: usize,
    /// The next file continues with the same tool (a split for size).
    same_tool_file: bool,
    /// The dialect check (#87) and the first line it rejected.
    checker: Checker,
    /// The lines the dialect check rejected (#87).
    rejected: DialectError,
    /// The Setup being written, for the dialect check.
    in_setup: Option<usize>,
    /// The way to the Setup's first toolpath, until it is there.
    approach: Option<Approach>,
    place: Standing,
    /// The tool whose length the Z zero of each work offset is for, where
    /// the operator sets it ([`Emitter::zeroes_tools`], #180).
    zeroed: BTreeMap<&'a str, u32>,
    /// The tool in the spindle has no Z zero in the work offset in use, so
    /// no height in work coordinates is right. It was taken up before.
    no_height: bool,
    /// Where the toolpaths of the tool in the spindle go on: Setup and
    /// toolpath.
    run_from: (usize, usize),
    /// The turn to the Setup's index angle waits until the tool is up, which
    /// it cannot be before the first tool change ([`Emitter::setup_rotary`]).
    index_due: bool,
    /// A manual NC item's text passed through as code is being written: it
    /// is not reshaped for a comment, nor given the post's replacements.
    pass_through: bool,
}

impl<'a> Emitter<'a> {
    fn new(job: &'a PostJob, cp: &'a CompiledPost) -> Emitter<'a> {
        let out = &cp.post.output;
        let mut e = Emitter {
            cp,
            job,
            eol: out.line_ending.as_str(),
            unit: out.units.per_mm(),
            lines: Vec::new(),
            line_map: Vec::new(),
            fallbacks: Fallbacks::default(),
            in_toolpath: None,
            line_no: cp.post.line_numbering.start,
            last_word: BTreeMap::new(),
            motion_code: None,
            prev_event: None,
            tool: None,
            spindle: None,
            coolant: Coolant::Off,
            feed: None,
            base: BTreeMap::new(),
            event: BTreeMap::new(),
            cx: BTreeMap::new(),
            at: None,
            emitted: BTreeMap::new(),
            dec_override: BTreeMap::new(),
            clamp: Clamp::Unknown,
            cuts_turning: false,
            turned_to: None,
            moved: false,
            wind: 0.0,
            a_at: None,
            spindle_stopped: false,
            inverse_time: false,
            cycle_open: None,
            cycle_hole: None,
            cycle_level: 0.0,
            per_revolution: false,
            next_cycle: None,
            descent_left: false,
            last_pos: None,
            pending_links: Vec::new(),
            comp: None,
            files: Vec::new(),
            top: 0,
            homed: false,
            bytes: 0,
            style: job.machine.tool_change,
            tool_name: String::new(),
            prev_tool: None,
            tool_no: 1,
            tool_runs: tool_runs(job),
            same_tool_file: false,
            checker: Checker::new(&cp.post),
            rejected: DialectError { groups: Vec::new() },
            in_setup: None,
            approach: None,
            place: Standing::Unknown,
            zeroed: BTreeMap::new(),
            no_height: false,
            run_from: (0, 0),
            index_due: false,
            pass_through: false,
        };
        e.init_program_values();
        e
    }

    fn init_program_values(&mut self) {
        let j = self.job;
        let text = |s: &str| Val::Text(s.to_owned());
        self.base
            .insert("UNITS", text(self.cp.post.output.units.code()));
        self.base.insert("DATE", text(&j.date));
        self.base.insert("TIME", text(&j.time));
        self.base.insert("FILE_NOTES", text(&j.notes));
        self.base.insert("MACHINE_NAME", text(&j.machine.name));
        self.base.insert("POST_ID", text(&j.provenance.post_id));
        self.base
            .insert("FLUUT_VERSION", text(env!("CARGO_PKG_VERSION")));
        let bounds = j
            .setups
            .iter()
            .flat_map(|s| &s.toolpaths)
            .fold(Aabb3::empty(), |b, t| b.union(&t.result.stats().bounds));
        if !bounds.is_empty() {
            for (k, v) in [
                ("XMIN", bounds.min.x()),
                ("YMIN", bounds.min.y()),
                ("ZMIN", bounds.min.z()),
                ("XMAX", bounds.max.x()),
                ("YMAX", bounds.max.y()),
                ("ZMAX", bounds.max.z()),
            ] {
                self.base.insert(k, Val::Num(v * self.unit));
            }
        }
        // Home: X0 Y0 at the highest safe Z, so a post that rapids to
        // `[ZH]` never goes down to the work zero.
        let home_z = j
            .setups
            .iter()
            .flat_map(|s| &s.toolpaths)
            .map(|t| t.safe_z)
            .chain(j.setups.iter().filter_map(|s| match s.approach {
                Some(Approach::Over(z)) => Some(z),
                _ => None,
            }))
            .fold(0.0_f64, f64::max);
        for (k, v) in [("XH", 0.0), ("YH", 0.0), ("ZH", home_z * self.unit)] {
            self.base.insert(k, Val::Num(v));
        }
        self.base.insert("LBRACKET", text("["));
        self.base.insert("RBRACKET", text("]"));
        let cx = &mut self.cx;
        cx.insert("machine.name".into(), Value::Str(j.machine.name.clone()));
        cx.insert(
            "machine.tool_changer".into(),
            Value::Str(j.machine.tool_changer.clone()),
        );
        cx.insert(
            "machine.has_rotary".into(),
            Value::Bool(j.machine.has_rotary),
        );
        cx.insert("machine.homed".into(), Value::Bool(j.machine.homed));
        cx.insert(
            "machine.tool_change".into(),
            Value::Str(self.style.as_str().into()),
        );
        // Until the header: nothing written yet.
        cx.insert("state.path_control".into(), Value::Str("none".into()));
        cx.insert("state.blend_tolerance".into(), Value::Num(0.0));
        for (name, v) in &self.cp.options {
            let v = match v {
                OptionValue::Num(n) => Value::Num(*n),
                OptionValue::Text(t) => Value::Str(t.clone()),
                OptionValue::Bool(b) => Value::Bool(*b),
            };
            cx.insert(format!("option.{name}"), v);
        }
        self.update_state_cx();
    }

    fn update_state_cx(&mut self) {
        let cx = &mut self.cx;
        cx.insert(
            "state.coolant".into(),
            Value::Str(self.coolant.as_str().into()),
        );
        cx.insert(
            "state.spindle_on".into(),
            Value::Bool(self.spindle.is_some()),
        );
        cx.insert(
            "state.spindle_rpm".into(),
            Value::Num(self.spindle.unwrap_or(0.0)),
        );
        cx.insert("state.feed".into(), Value::Num(self.feed.unwrap_or(0.0)));
        cx.insert(
            "state.rotary_clamped".into(),
            Value::Bool(self.clamp == Clamp::On),
        );
        cx.insert("state.moved".into(), Value::Bool(self.moved));
    }

    /// Values of the first Setup and toolpath that moves, for the header.
    fn preload_first_toolpath(&mut self) {
        let job = self.job;
        let first = job.setups.iter().enumerate().find_map(|(si, s)| {
            s.toolpaths
                .iter()
                .enumerate()
                .find(|(_, t)| moves(t))
                .map(|(ti, t)| (si, s, ti, t))
        });
        if let Some((si, s, ti, tp)) = first {
            // A work offset the post cannot write is refused at the Setup.
            self.run_from = (si, ti);
            let _ = self.setup_values(si, s);
            self.toolpath_values(ti, tp);
        }
    }

    fn run(&mut self) -> Result<(), EmitError> {
        self.preload_first_toolpath();
        self.file_start();
        self.header();
        for (si, setup) in self.job.setups.iter().enumerate() {
            self.in_setup = Some(si);
            self.setup_values(si, setup)?;
            self.needs_axis(setup)?;
            // The tool rises before the work offset changes: the height may
            // be one of the Setup before.
            // Between two offsets it goes up, across and down always (#195):
            // how far apart their zeros are is not known, nor what is between.
            let from = si.checked_sub(1).map(|p| &self.job.setups[p]);
            let other_offset =
                self.moved && from.is_some_and(|f| f.work_offset != setup.work_offset);
            self.approach = if other_offset {
                Some(Approach::Top)
            } else {
                setup.approach
            };
            // Before the tool goes on in an offset where it has no Z zero
            // too (#180): no height is known there.
            let no_zero = self.no_zero_in(setup);
            if no_zero {
                self.stop_spindle_and_coolant();
            }
            // Nor before the stop where the operator sets the zero of this
            // offset again (#194).
            let no_height =
                no_zero || (setup.new_zero && self.moved && self.place != Standing::Unknown);
            // In a Setup of stops only the tool has stayed up, and Z in its
            // offset is not known: up may be down there.
            let still_up = self.place == Standing::Up
                && !self.reaches_top()
                && from.is_some_and(|f| !f.toolpaths.iter().any(moves));
            let retracts =
                self.moved && !still_up && (self.approach == Some(Approach::Top) || no_height);
            let at_top = retracts && self.safe_retract(Retract::Setup);
            self.no_height = no_zero;
            self.block("setup_start");
            if no_height && !at_top && setup.kind == SetupKind::Indexed {
                // The turn waits for the height that the new zero gives.
                self.index_due = self.cp.post.turns(self.job.machine.rotary.letter);
                self.update_state_cx();
            } else {
                self.setup_rotary(setup, at_top || no_height);
            }
            if retracts {
                self.place = Standing::Up;
            }
            for (ti, tp) in setup.toolpaths.iter().enumerate() {
                self.toolpath(si, ti, tp)?;
            }
            self.turn_that_waits();
            self.block("setup_end");
            self.in_setup = None;
        }
        self.stop_spindle_and_coolant();
        self.park_at_end();
        self.block("footer");
        self.file_end();
        Ok(())
    }

    /// The header of every file, then its path control (#85).
    fn header(&mut self) {
        self.block("header");
        // A controller left in inverse time by an earlier program would run
        // the first cut in no time (#116).
        if self.cp.post.inverse_time()
            && !self.lines.iter().any(|l| {
                let code = l.split(';').next().unwrap_or("");
                crate::dialect::codes_in(code).iter().any(|c| c == "G94")
            })
        {
            self.push_line("G94".into(), false, true);
        }
        self.path_control();
    }

    /// The exact stop or the blending the post's options ask for, where the
    /// controller has it; where it does not, one warning for the whole
    /// program. Nothing for `none`: the controller stays as it is set.
    fn path_control(&mut self) {
        let cp = self.cp;
        let pc = &cp.post.path_control;
        let mode = match cp.option(PATH_CONTROL) {
            Some(OptionValue::Text(t)) if t != "none" => t.as_str(),
            _ => return,
        };
        let blend = mode == "blend";
        let exact_stop = pc.exact_stop();
        let why = if blend && !pc.blends() {
            Some("post-reason-no-blend")
        } else if !blend && exact_stop.is_none() {
            Some("post-reason-no-exact-stop")
        } else if !cp.post.declares_block("path_control") {
            Some("post-reason-no-path-control-block")
        } else {
            None
        };
        let first_file = self.files.is_empty();
        if let Some(why) = why {
            if first_file {
                self.fall_back(WarningKind::PathControlDropped, Reason::msg(why));
            }
            return;
        }
        // The option is in mm; the controller's unit for the line.
        let mm = match cp.option(BLEND_TOLERANCE) {
            Some(OptionValue::Num(n)) if blend => *n,
            _ => 0.0,
        };
        let tolerance = match pc.tolerance {
            BlendTolerance::None => 0.0,
            BlendTolerance::Program => mm * self.unit,
            BlendTolerance::Inch => mm / 25.4,
        };
        if first_file && mm > 0.0 && pc.tolerance == BlendTolerance::None {
            self.fall_back(
                WarningKind::BlendToleranceDropped,
                Reason::with(
                    "post-reason-no-blend-tolerance",
                    "tolerance",
                    mm.to_string(),
                ),
            );
        }
        self.cx
            .insert("state.path_control".into(), Value::Str(mode.into()));
        self.cx
            .insert("state.blend_tolerance".into(), Value::Num(tolerance));
        // Six decimals: a hundredth of a millimetre is 0.000394 inches.
        let fmt = WordFmt {
            decimals: 6,
            ..WordFmt::default()
        };
        let text = format_number(tolerance, &fmt, &cp.post.output.decimal_char);
        self.event.clear();
        self.event.insert("BLEND_TOLERANCE", Val::Text(text));
        self.event
            .insert("EXACT_STOP", Val::Text(exact_stop.unwrap_or("").into()));
        self.block("path_control");
        self.event.clear();
    }

    /// The start of every file (issue #79): `%`, the program number, the
    /// `program_start` block, then the provenance comments.
    fn file_start(&mut self) {
        if self.cp.post.program.percent {
            self.push_line("%".into(), false, false);
        }
        if let Some(OptionValue::Num(n)) = self.cp.option(O_NUMBER)
            && *n > 0.0
        {
            // Each file of a split program is a program of its own, and
            // two programs in a controller cannot share a number.
            let n = n + self.files.len() as f64;
            let text = match self.cp.post.words.get("O") {
                Some(f) => format!(
                    "{}{}",
                    f.prefix,
                    format_number(n, f, &self.cp.post.output.decimal_char)
                ),
                None => format!("O{n}"),
            };
            self.push_line(text, false, false);
        }
        self.block("program_start");
        self.provenance();
        self.zeros_in_words();
        if self.style == ToolChangeStyle::OneFilePerTool {
            self.tool_file_comments();
        }
        self.top = self.lines.len();
    }

    /// Where the Setups say that their work zeros are, in every file: the
    /// operator sets them before the program starts.
    fn zeros_in_words(&mut self) {
        let job = self.job;
        for text in job.setups.iter().flat_map(|s| &s.zero_words) {
            for line in self.comment_lines(text, false) {
                self.push_line(line, false, false);
            }
        }
    }

    /// With one file per tool, each file starts with its tool and the tool
    /// it follows (#80), after the provenance comments.
    fn tool_file_comments(&mut self) {
        let (Some(Val::Num(t)), Some(Val::Text(name))) = (
            self.base.get("T").cloned(),
            self.base.get("TOOLNAME").cloned(),
        ) else {
            return;
        };
        let name = self.user_text("TOOLNAME", &name);
        let first = format!("Tool {} of {}: T{t} {name}", self.tool_no, self.tool_runs);
        let second = if self.same_tool_file {
            "Same tool as the file before".to_owned()
        } else {
            match &self.prev_tool {
                Some((n, prev)) => format!("Follows T{n}: {}", self.user_text("TOOLNAME", prev)),
                None => "First tool".to_owned(),
            }
        };
        let zeros = self.zeros_of_run();
        for text in [Some(first), Some(second), zeros].into_iter().flatten() {
            for line in self.comment_lines(&text, false) {
                self.push_line(line, false, false);
            }
        }
    }

    /// One file per tool, in a program with several work offsets: where the
    /// tool of this file needs its Z zero (#180). Nothing in the file asks
    /// for it.
    fn zeros_of_run(&mut self) -> Option<String> {
        let job = self.job;
        let (si, ti) = self.run_from;
        let first = &job.setups.first()?.work_offset;
        if job.setups.iter().all(|s| s.work_offset == *first) {
            return None;
        }
        let tool = job.setups[si].toolpaths[ti].tool.number;
        let mut offsets: Vec<&str> = Vec::new();
        let rest = job.setups[si..].iter().enumerate().flat_map(|(k, s)| {
            let from = if k == 0 { ti } else { 0 };
            s.toolpaths[from..].iter().map(move |t| (s, t))
        });
        for (s, t) in rest.filter(|(_, t)| moves(t)) {
            if t.tool.number != tool {
                break;
            }
            if !offsets.contains(&s.work_offset.as_str()) {
                offsets.push(&s.work_offset);
            }
        }
        let list = offsets.join(" and ");
        if offsets.len() > 1 {
            self.fallbacks.record(
                WarningKind::ZeroInEachOffset,
                Some((si, ti)),
                Reason::Message {
                    id: "post-reason-zero-in-each-offset",
                    args: vec![("tool", tool.to_string()), ("offsets", list.clone())],
                },
            );
        }
        Some(format!(
            "Before you start: set Z zero for T{tool} in {list}"
        ))
    }

    /// The operator sets Z zero for each tool, in the work offset in use at
    /// that moment, and the program can ask for it: a pause that applies no
    /// stored length, and `M6` with a touch off that the controller does not
    /// keep in its tool table.
    fn zeroes_tools(&self) -> bool {
        matches!(
            self.style,
            ToolChangeStyle::Pause | ToolChangeStyle::M6TouchOff
        ) && self.length_at_change() == LengthAtChange::Operator
    }

    /// The tool in the spindle has no Z zero in the work offset of `s`: the
    /// program has to ask for it, or this tool does not cut there. With one
    /// file per tool the operator set the zeros of the file's tool before
    /// the start, in the offsets that the file names.
    fn no_zero_in(&self, s: &SetupJob) -> bool {
        let known = self.zeroed.get(s.work_offset.as_str()) == self.tool.as_ref();
        if known || self.tool.is_none() {
            return false;
        }
        if self.style == ToolChangeStyle::OneFilePerTool {
            let first = s.toolpaths.iter().find(|t| moves(t));
            return first.map(|t| t.tool.number) != self.tool;
        }
        self.zeroes_tools()
    }

    /// The Z zero of `tool` in the work offset of `s` is set.
    fn zero_is_set(&mut self, s: &'a SetupJob, tool: u32) {
        self.zeroed.insert(&s.work_offset, tool);
        self.no_height = false;
    }

    /// `text` as the engine's own comment lines (#84): in the post's first
    /// comment form, its characters and parentheses made safe as user text
    /// is, and wrapped onto more lines where it is longer than a line.
    /// `numbered`: the lines get line numbers, which take room.
    fn comment_lines(&mut self, text: &str, numbered: bool) -> Vec<String> {
        let post = &self.cp.post;
        let style = post.comments.styles[0];
        let ctx = match style.close() {
            Some(_) => Place::Parentheses,
            None => Place::ToEnd,
        };
        let body = self.safe_text(text, ctx);
        let max = post.output.max_line_length;
        let ln = &post.line_numbering;
        let number = if numbered && ln.enabled && style != CommentStyle::ColonLine {
            ln.prefix.chars().count() + ln.maximum.to_string().len() + 1
        } else {
            0
        };
        let room = if max == 0 {
            0
        } else {
            max.saturating_sub(number).max(1)
        };
        text::wrap(&body, style, room)
    }

    /// User text made safe for where it goes (#84): its characters mapped
    /// into those the controller reads, and, inside a comment in
    /// parentheses, the parentheses that would end or nest it made
    /// brackets. Each change is a warning.
    fn safe_text(&mut self, s: &str, ctx: Place) -> String {
        let post = &self.cp.post;
        let (mut out, mapped) = text::map_chars(s, post.output.characters);
        if mapped {
            self.fall_back(
                WarningKind::CharactersReplaced,
                Reason::with(
                    "post-reason-characters",
                    "characters",
                    post.output.characters.as_str().to_owned(),
                ),
            );
        }
        if ctx == Place::Parentheses && !self.pass_through {
            let (r, changed) = text::in_parentheses(&out, post.comments.nesting);
            if changed {
                self.fall_back(
                    WarningKind::CommentTextReshaped,
                    Reason::msg(if post.comments.nesting {
                        "post-reason-comment-unpaired"
                    } else {
                        "post-reason-comment-nesting"
                    }),
                );
            }
            out = r;
        }
        if ctx == Place::Quoted {
            out = text::in_quotes(&out);
        }
        out
    }

    /// The end of every file: the `program_end` block (the controller's end
    /// code, or nothing for a no-op) and the closing `%`.
    fn file_end(&mut self) {
        self.block("program_end");
        if self.cp.post.program.percent {
            self.push_line("%".into(), false, false);
        }
    }

    fn finish(mut self) -> PostOutput {
        self.close_file();
        let mut files = Vec::new();
        let all = std::mem::take(&mut self.files);
        let count = all.len();
        for (k, mut f) in all.into_iter().enumerate() {
            let top = self.top_comments(&f, k + 1, count);
            for e in self.line_map.iter_mut().filter(|e| e.file == k) {
                e.line += top.len();
            }
            f.lines.splice(f.top..f.top, top);
            let mut text = f.lines.join(self.eol);
            if !text.is_empty() {
                text.push_str(self.eol);
            }
            files.push(text);
        }
        for c in &self.job.provenance.changed {
            if c.newer_original {
                let args = vec![("kind", c.kind.to_owned()), ("id", c.id.clone())];
                let id = "post-reason-newer-original";
                self.fallbacks.record(
                    WarningKind::NewerOriginals,
                    None,
                    Reason::Message { id, args },
                );
            }
        }
        PostOutput {
            warnings: self.fallbacks.group(self.job, &self.cp.warnings),
            files,
            line_map: self.line_map,
        }
    }

    /// The comments at the top of file `n` of `count` that are known only
    /// once the program is written: which file it is (#182), and that its
    /// moves need a homed machine (#172).
    fn top_comments(&mut self, f: &FileLines, n: usize, count: usize) -> Vec<String> {
        let which = (count > 1).then(|| format!("File {n} of {count}"));
        let homed = f.homed.then(|| {
            "Moves in machine coordinates: home the machine before you run this".to_owned()
        });
        [which, homed]
            .into_iter()
            .flatten()
            .flat_map(|t| self.comment_lines(&t, false))
            .collect()
    }

    fn close_file(&mut self) {
        let lines = std::mem::take(&mut self.lines);
        self.files.push(FileLines {
            lines,
            top: self.top,
            homed: std::mem::take(&mut self.homed),
        });
        self.top = 0;
        self.bytes = 0;
        self.reset_modal();
    }

    /// The next file is a program of its own (#119): the controller knows
    /// nothing of what the file before set. The first cut writes its feed,
    /// and the first moves write their motion code, plane and every
    /// position word again, however the file before ended. Used by every
    /// kind of split.
    fn reset_modal(&mut self) {
        self.clamp = Clamp::Unknown;
        self.turned_to = None;
        self.feed = None;
        self.last_word.clear();
        self.emitted.clear();
        self.motion_code = None;
        self.prev_event = None;
        self.last_pos = None;
        self.place = Standing::Unknown;
        self.dec_override.clear();
        self.update_state_cx();
    }

    /// Ends the current file and starts the next (spec 05 §5.5
    /// `max_file_size`). Each file is a whole program: its frame (`%`, the
    /// next program number, `program_start`), provenance, header, the
    /// Setup's `setup_start` (its work offset) and index turn, spindle and
    /// coolant restored, …, footer, `program_end`. The tool stays loaded,
    /// and the rotary axis is clamped between the files.
    fn split_file(&mut self, setup: &SetupJob, toolpath_z: Option<f64>, start: Option<AxisPos>) {
        self.leave_inverse_time();
        // The linking rapid that ends the file can be low, inside a pocket.
        // Rise to the clearance height of the toolpath before the footer
        // stops the spindle, and come back there in the next file (#119).
        let present = self.last_pos.map(|p| p.xyz.z());
        let clearance = match (toolpath_z, present) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        if let Some(c) = clearance
            && present.is_none_or(|z| z < c - SAME)
        {
            self.event.clear();
            self.event.insert("Z", Val::Num(c * self.unit));
            self.render("rapid", true);
            self.prev_event = Some("rapid".to_owned());
            self.event.clear();
        }
        self.clamp_axis();
        self.block("footer");
        self.file_end();
        self.close_file();
        self.same_tool_file = true;
        self.file_start();
        self.same_tool_file = false;
        self.header();
        // A program of its own: its Setup's work offset again (#80).
        self.block("setup_start");
        // The header may cancel the length offset (`G49`) while the tool
        // stays loaded: apply it again.
        if let Some(tool) = self.tool
            && self.length_at_change() == LengthAtChange::Offset
        {
            self.apply_tool_length(tool);
        }
        self.setup_rotary(setup, false);
        if self.cuts_turning {
            self.unclamp_axis();
        }
        if self.spindle.is_some() {
            self.start_spindle();
        }
        if self.coolant != Coolant::Off {
            self.block("coolant_on");
        }
        // Up, over the start of the pass and down to it, before the pass's
        // first move, whatever that is.
        if let Some(start) = start {
            self.go_to_start(setup, &start, clearance);
        }
    }

    /// How the length of a newly loaded tool is set, by the machine's tool
    /// change style (#80):
    ///
    /// - one file per tool: the operator zeroes each tool;
    /// - pause: the re-probe sets it; without one, `G43 H` where the
    ///   controller has a tool table (a re-probe is always made on `none`);
    /// - M6 with touch off: `G43 H` only where the controller keeps the
    ///   touch off in its tool table (`touch_off_g43`);
    /// - M6 with a tool table: `G43 H`, or nothing where M6 applies the
    ///   stored length itself (Masso, `m6_applies_length`).
    fn length_at_change(&self) -> LengthAtChange {
        let tl = &self.cp.post.tool_length;
        let offset_if = |yes: bool| {
            if yes {
                LengthAtChange::Offset
            } else {
                LengthAtChange::Operator
            }
        };
        match self.style {
            ToolChangeStyle::OneFilePerTool => LengthAtChange::Operator,
            ToolChangeStyle::Pause => offset_if(!self.reprobe() && tl.method == LengthMethod::G43H),
            ToolChangeStyle::M6TouchOff => offset_if(tl.touch_off_g43),
            ToolChangeStyle::M6ToolTable => offset_if(tl.method == LengthMethod::G43H),
        }
    }

    /// The stored length of tool `tool` takes effect: the post's
    /// `tool_length` block, or, where it has none and says so
    /// (`tool_length.write_g43_h`), `G43 H`. Only for
    /// [`LengthAtChange::Offset`], which only `g43_h` posts reach.
    fn apply_tool_length(&mut self, tool: u32) {
        if self.has("tool_length") {
            self.block("tool_length");
        } else if self.cp.post.tool_length.write_g43_h {
            self.push_line(format!("G43 H{tool}"), false, true);
        }
    }

    /// The pause re-probes Z: the machine asks for it, or the post has no
    /// length offset to apply instead.
    fn reprobe(&self) -> bool {
        self.job.machine.reprobe_z || self.cp.post.tool_length.method == LengthMethod::None
    }

    /// The machine's style, if the post cannot write it.
    fn unwritable_style(&self) -> Option<String> {
        let s = self.style;
        let offers = &self.cp.post.tool_change.styles;
        if offers.contains(&s) {
            return None;
        }
        let list: Vec<&str> = offers.iter().map(|s| s.as_str()).collect();
        Some(format!(
            "the machine's tool change style \"{}\" is not one this post can write \
             (it offers: {}); choose another in the Machines window",
            s.as_str(),
            list.join(", ")
        ))
    }

    /// Ends the file and starts the next for the next tool (one file per
    /// tool). The tool in the spindle is `tool`, named `name`.
    fn new_tool_file(&mut self, tool: u32, setup: &SetupJob) {
        self.park_at_end();
        self.block("footer");
        self.file_end();
        self.close_file();
        self.prev_tool = Some((tool, std::mem::take(&mut self.tool_name)));
        self.tool_no += 1;
        // The operator zeroes the next tool before this file starts, and the
        // turn of the Setup is made again.
        self.no_height = false;
        self.index_due = false;
        self.file_start();
        self.header();
        // A program of its own: its Setup's work offset and index again.
        self.block("setup_start");
        self.setup_rotary(setup, false);
    }

    /// The pause before the next tool (#80): safe retract, park, the stop
    /// that names the tool, and the Z re-probe. The spindle and coolant are
    /// off already.
    fn pause_for_tool(&mut self) {
        self.retract_and_park(Retract::Pause);
        self.block("tool_pause");
        if self.reprobe() {
            self.reprobe_z();
        }
    }

    /// The re-probe after a pause, or in a work offset where the tool has no
    /// Z zero yet (#180): a probing cycle to the machine's touch plate where
    /// the post has one, else the stop that asks for Z zero. The plate's X
    /// and Y are a place in the program's first work offset; in another one
    /// the same numbers are another place.
    fn reprobe_z(&mut self) {
        let Some(plate) = self.job.machine.touch_plate else {
            self.block("tool_probe");
            return;
        };
        // The operator changed the tool since the retract: it must go up
        // again before it goes across to the plate (#170). No height in work
        // coordinates is known until the plate has set it, so without the
        // top of the machine the operator sets Z zero.
        let no_cycle = if !self.cp.post.probe.g38_2 {
            Some("post-reason-probe-as-prompt")
        } else if !self.job.machine.homed {
            Some("post-reason-probe-not-homed")
        } else if !self.reaches_top() {
            Some("post-reason-probe-no-top")
        } else if self.in_setup.is_some_and(|si| {
            let setups = &self.job.setups;
            setups[si].work_offset != setups[0].work_offset
                || setups[..=si]
                    .iter()
                    .any(|s| s.new_zero && s.work_offset == setups[0].work_offset)
        }) {
            Some("post-reason-probe-other-offset")
        } else {
            None
        };
        if let Some(why) = no_cycle {
            self.fall_back(WarningKind::ProbesAsPrompts, Reason::msg(why));
            self.block("tool_probe");
            return;
        }
        self.safe_retract(Retract::Pause);
        let u = self.unit;
        for (k, v) in [
            ("PROBE_X", plate.position[0] * u),
            ("PROBE_Y", plate.position[1] * u),
            ("PROBE_DEPTH", plate.max_depth * u),
            ("PROBE_FEED", plate.probe_feed * u),
            ("PLATE_THICKNESS", plate.thickness * u),
        ] {
            self.event.insert(k, Val::Num(v));
        }
        self.block("tool_probe_cycle");
        self.event.clear();
    }

    /// The end of a program when the machine parks there: the safe retract
    /// and the park of a pause. The spindle and coolant are off already.
    fn park_at_end(&mut self) {
        if self.job.machine.park_at_end {
            self.retract_and_park(Retract::End);
        }
    }

    /// The words of a rapid in machine coordinates.
    fn g53(&self) -> &'static str {
        if self.cp.post.machine_moves.g53_alone {
            "G53"
        } else {
            "G53 G0"
        }
    }

    /// The program can take the tool to the top of the machine's Z travel:
    /// the machine is homed (#172), and the post has `G53` and the height.
    fn reaches_top(&self) -> bool {
        let moves = &self.cp.post.machine_moves;
        let m = &self.job.machine;
        m.homed && moves.g53 && (m.z_top.is_some() || !moves.needs_z_top)
    }

    /// The safe retract: G53 Z to the top of the machine's travel. Whether
    /// the tool is there; else, on a machine that is not homed and with a
    /// post without G53, it goes to the highest safe Z in work coordinates,
    /// with a warning for the move `why`.
    fn safe_retract(&mut self, why: Retract) -> bool {
        if self.reaches_top() {
            let z = self.job.machine.z_top.unwrap_or(0.0) * self.unit;
            let line = format!("{} {}", self.g53(), self.word_text("Z", z));
            self.engine_line(line);
            return true;
        }
        if self.no_height {
            return false;
        }
        // In work coordinates, to the highest safe Z of the program.
        let zh = self.highest_safe_z() * self.unit;
        self.event.clear();
        self.event.insert("Z", Val::Num(zh));
        self.last_word.remove("Z");
        self.render("rapid", true);
        self.event.clear();
        self.after_block();
        self.fall_back(
            WarningKind::RetractsInWorkCoordinates,
            Reason::msg(why.reason(self.job.machine.homed)),
        );
        false
    }

    /// The safe retract and the park by the post's park method, with a
    /// warning where there is neither. A park is a move in machine
    /// coordinates, so a machine that is not homed stays where it is.
    fn retract_and_park(&mut self, why: Retract) {
        self.safe_retract(why);
        if !self.job.machine.homed {
            self.fall_back(WarningKind::ParksDropped, Reason::msg(why.no_park(false)));
            return;
        }
        if self.no_height && self.place == Standing::Unknown && !self.reaches_top() {
            // A stop came after the last retract, and none is possible now.
            self.fall_back(
                WarningKind::ParksDropped,
                Reason::msg("post-reason-park-no-height"),
            );
            return;
        }
        let cp = self.cp;
        let g53 = self.g53();
        let park = &cp.post.park;
        let (x0, y0) = (self.word_text("X", 0.0), self.word_text("Y", 0.0));
        let lines = match (park.method, park.g28) {
            (ParkMethod::G28, G28Meaning::Homing) => vec!["G28 X Y".to_owned()],
            (ParkMethod::G28, _) => vec![format!("G91 G28 {x0} {y0}"), "G90".to_owned()],
            (ParkMethod::G30, _) => vec![format!("G91 G30 {x0} {y0}"), "G90".to_owned()],
            (ParkMethod::G53, _) => {
                let [x, y] = park.position.unwrap_or([0.0, 0.0]);
                let (x, y) = (
                    self.word_text("X", x * self.unit),
                    self.word_text("Y", y * self.unit),
                );
                vec![format!("{g53} {x} {y}")]
            }
            (ParkMethod::None, _) => {
                self.fall_back(WarningKind::ParksDropped, Reason::msg(why.no_park(true)));
                Vec::new()
            }
        };
        for l in lines {
            self.engine_line(l);
        }
    }

    /// `v` formatted as the post's word `key` (its prefix and decimals), or
    /// as `key` and the number where the post has no such word.
    fn word_text(&self, key: &str, v: f64) -> String {
        let dc = &self.cp.post.output.decimal_char;
        match self.cp.post.words.get(key) {
            Some(f) => format!("{}{}", f.prefix, format_number(v, f, dc)),
            None => format!("{key}{}", format_number(v, &WordFmt::default(), dc)),
        }
    }

    /// A line the engine writes itself (the safe retract and the park of a
    /// pause): numbered and substituted like a block line, and followed by
    /// the safety rule, since it moves the machine.
    fn engine_line(&mut self, mut text: String) {
        for (from, to) in &self.cp.post.output.substitute {
            text = text.replace(from.as_str(), to);
        }
        self.push_line(text, false, true);
        self.after_block();
    }

    /// The rotary axis's word for `deg` degrees of the path: the angle that turns the
    /// part right-handed about the axis. The only place where the machine's
    /// direction changes a sign (#69).
    fn a_word(&self, deg: f64) -> f64 {
        if self.job.machine.rotary.reversed {
            -deg
        } else {
            deg
        }
    }

    /// The angle to write for a rapid that turns the rotary axis to `written`
    /// (the path's angle, as `a_word` gives it, with the turn so far). On an
    /// axis that takes the nearest angle it is the angle of the same
    /// orientation on the part that is nearest to where the axis stands (a
    /// half turn away at most), and the moves after it keep that turn
    /// (#120). Any other axis goes to `written`.
    fn nearest_a(&mut self, written: f64) -> f64 {
        if !self.job.machine.rotary.takes_nearest() {
            return written;
        }
        let Some(at) = self.a_at else {
            return written;
        };
        let k = whole_turns(written - at);
        self.wind -= 360.0 * k;
        written - 360.0 * k
    }

    /// Writes the codes that let the rotary axis go, before it turns.
    fn unclamp_axis(&mut self) {
        if self.clamp != Clamp::Off {
            let code = self.job.machine.rotary.unclamp.as_deref();
            self.clamp_codes("rotary_unclamp", "UNCLAMP_CODE", code, Clamp::Off);
        }
    }

    /// Writes the codes that hold the rotary axis, once it has been let go.
    fn clamp_axis(&mut self) {
        if self.clamp == Clamp::Off {
            let code = self.job.machine.rotary.clamp.as_deref();
            self.clamp_codes("rotary_clamp", "CLAMP_CODE", code, Clamp::On);
        }
    }

    /// The machine's `code` through the post's `block`, or as a line of its
    /// own where the post has none.
    fn clamp_codes(&mut self, block: &str, name: &'static str, code: Option<&str>, to: Clamp) {
        if !self.has_clamp() {
            return;
        }
        self.event.clear();
        if let Some(c) = code {
            self.event.insert(name, Val::Text(c.to_owned()));
        }
        if self.has(block) {
            self.block(block);
        } else if let Some(c) = code {
            self.engine_line(c.to_owned());
        }
        self.event.clear();
        self.clamp = to;
        self.update_state_cx();
    }

    /// Clamp codes are written: the machine has them, or the post its own.
    fn has_clamp(&self) -> bool {
        let r = &self.job.machine.rotary;
        r.clamp.is_some()
            || r.unclamp.is_some()
            || self.has("rotary_clamp")
            || self.has("rotary_unclamp")
    }

    /// The clamp before a segment (#69): off before a turn; on again before
    /// anything else, except in a toolpath that cuts while the axis turns.
    fn clamp_for(&mut self, seg: &Segment) {
        if self.turns(seg) {
            self.unclamp_axis();
        } else if !self.cuts_turning {
            self.clamp_axis();
        }
        if let Some(b) = seg.end().filter(|b| b.a.is_some() || b.b.is_some()) {
            self.turned_to = Some([b.a, b.b]);
        }
    }

    /// `seg` turns the rotary axis from where this file left it.
    fn turns(&self, seg: &Segment) -> bool {
        seg.end()
            .is_some_and(|b| (b.a.is_some() || b.b.is_some()) && self.turned_to != Some([b.a, b.b]))
    }

    /// Refuses a Setup that turns the rotary axis on a post without an axis
    /// of the machine's letter (#88): its angles would be left out, or be
    /// written to another axis. An indexed Setup that needs no turn posts
    /// with any post (#100).
    fn needs_axis(&self, s: &SetupJob) -> Result<(), EmitError> {
        let ends = || {
            let segs = s.toolpaths.iter().flat_map(|t| t.result.segments());
            segs.flat_map(|g| [g.start(), g.end()]).flatten()
        };
        let refuse = |what: String| {
            Err(EmitError::Refused {
                setup: s.name.clone(),
                toolpath: None,
                capability: Capability::Rotary,
                what,
            })
        };
        if ends().any(|p| p.b.is_some()) {
            return refuse("its toolpaths turn a second rotary axis, and posts write one".into());
        }
        let letter = self.job.machine.rotary.letter;
        let l = letter.as_str();
        let does = if let Some(v) = index_turn(s) {
            format!("is turned to {l}{v}")
        } else if s.kind == SetupKind::Rotary || ends().any(|p| p.a.is_some()) {
            format!("turns the {l} axis as it cuts")
        } else {
            return Ok(());
        };
        let post = &self.cp.post;
        if post.turns(letter) {
            return Ok(());
        }
        let id = match self.job.provenance.post_id.as_str() {
            "" => String::new(),
            id => format!(" {id}"),
        };
        refuse(format!(
            "the Setup {does}, and the post{id} has no {l} axis (its axes: {}); choose a post \
             with a rotary {l} axis",
            post.axes().join(", ")
        ))
    }

    /// A rapid along X, Y and the rotary axis to `over`, or along Z to `z`,
    /// with the words of those axes only.
    fn rapid_to(&mut self, over: Option<&AxisPos>, z: Option<f64>) {
        self.event.clear();
        if let Some(p) = over {
            self.event.insert("X", Val::Num(p.xyz.x() * self.unit));
            self.event.insert("Y", Val::Num(p.xyz.y() * self.unit));
            if let Some(a) = p.a {
                let letter = self.job.machine.rotary.letter.as_str();
                let w = self.nearest_a(self.a_word(a) + self.wind);
                self.a_at = Some(w);
                self.event.insert(letter, Val::Num(w));
            }
        }
        if let Some(z) = z {
            self.event.insert("Z", Val::Num(z * self.unit));
        }
        self.cx
            .insert("state.moved".into(), Value::Bool(self.moved));
        // The post's own form of a first rapid counts here too: it may
        // switch the tool length on.
        let first = self.prev_event.as_deref() != Some("rapid") && self.has("first_rapid");
        self.render(if first { "first_rapid" } else { "rapid" }, true);
        self.prev_event = Some("rapid".to_owned());
        self.event.clear();
    }

    /// Takes the tool up from wherever it is, along Z alone (#170): to the
    /// top of the machine's travel, or, where the program cannot go there,
    /// to `z` in work coordinates.
    fn rise(&mut self, z: f64) {
        if self.reaches_top() {
            self.safe_retract(Retract::Setup);
        } else {
            self.last_word.remove("Z");
            self.rapid_to(None, Some(z));
        }
        self.place = Standing::Up;
    }

    /// The way to `start`, where a toolpath or a pass of it begins. From an
    /// unknown place: up along Z alone, across, and down along Z alone; the
    /// tool may stand on the stock beside a clamp (#170). The height is that
    /// of the start, which is above the stock and every fixture of the
    /// Setup, or `over` or the [`Approach`] where they are higher.
    fn go_to_start(&mut self, setup: &SetupJob, start: &AxisPos, over: Option<f64>) {
        let approach = self.approach.take();
        if self.place == Standing::Unknown {
            let mut z = over.map_or(start.xyz.z(), |o| o.max(start.xyz.z()));
            match approach {
                Some(Approach::Over(h)) => z = z.max(h),
                // Nothing is known of the heights in the offset before.
                Some(Approach::Top) => z = z.max(self.highest_safe_z()),
                None => {}
            }
            if self.index_due || setup.kind == SetupKind::Rotary {
                z = setup.turn_z.map_or(z, |t| z.max(t));
            }
            self.rise(z);
        }
        if std::mem::take(&mut self.index_due) {
            self.turn_index();
        }
        let to_start = Segment::Line {
            a: *start,
            b: *start,
            m: MotionInfo::new(Motion::Rapid, FeedRef::Rapid, 0.0),
        };
        self.clamp_for(&to_start);
        if self.place == Standing::Up {
            self.rapid_to(Some(start), None);
        }
        self.motion("rapid", start, None, Vec::new());
        self.place = Standing::Known;
    }

    /// The highest safe Z of the program (`[ZH]`), mm.
    fn highest_safe_z(&self) -> f64 {
        match self.base.get("ZH") {
            Some(Val::Num(z)) => *z / self.unit,
            _ => 0.0,
        }
    }

    /// Rotary state at a Setup start (spec 05 §5.6), and again at the start
    /// of each later file of the Setup. The axis turns here (an
    /// index) or on the first move (a rotary Setup). The tool first rises to
    /// the Setup's turn height, clear of everything that turns, and over the
    /// fixtures on its way from the Setup before ([`Approach`]). `at_top`:
    /// it is above everything already.
    ///
    /// At the start of a program that loads its first tool with `M6`, no
    /// work Z is right yet. Where the machine cannot go to its top either,
    /// the turn waits for the tool ([`Emitter::go_to_start`]).
    fn setup_rotary(&mut self, s: &SetupJob, at_top: bool) {
        let letter = self.job.machine.rotary.letter;
        let indexes = s.kind == SetupKind::Indexed && self.cp.post.turns(letter);
        let turn = s.turn_z.filter(|_| s.kind != SetupKind::ThreeAxis);
        let over = match self.approach {
            Some(Approach::Over(z)) => Some(z),
            // Never down before the turn.
            Some(Approach::Top) if turn.is_some() => Some(self.highest_safe_z()),
            _ => None,
        };
        let mut z = turn.into_iter().chain(over).reduce(f64::max);
        if at_top {
            z = None;
        } else if self.place == Standing::Unknown && indexes {
            // The tool may stand on the part that turns.
            let start = s.toolpaths.iter().filter(|t| moves(t));
            let start = start.map(|t| t.safe_z).fold(0.0, f64::max);
            z = Some(z.map_or(start, |z| z.max(start)));
        } else if !self.moved {
            z = None;
        }
        if let Some(z) = z {
            if self.place != Standing::Unknown {
                self.rapid_to(None, Some(z));
                self.place = Standing::Up;
            } else if self.tool.is_some() || !self.style.is_m6() || self.reaches_top() {
                self.rise(z);
            } else {
                self.index_due = indexes;
                self.update_state_cx();
                return;
            }
        }
        if indexes {
            self.turn_index();
        }
        // An indexed Setup that needs no turn may have a post with no axis
        // to turn ([`Emitter::needs_axis`]). A rotary Setup's toolpaths turn
        // the axis, each with its clamp codes ([`Emitter::clamp_for`]).
        self.update_state_cx();
    }

    /// Makes a turn that still waits for the tool, where no move comes before
    /// it. No height is known then, so nothing takes the tool up: the warning
    /// tells the operator to do it (#206).
    fn turn_that_waits(&mut self) {
        if !std::mem::take(&mut self.index_due) {
            return;
        }
        if self.place == Standing::Unknown {
            self.fall_back(
                WarningKind::TurnsBeforeRise,
                Reason::msg("post-reason-turn-before-rise"),
            );
        }
        self.turn_index();
    }

    /// Turns the rotary axis to the Setup's index angle, between its clamp
    /// codes.
    fn turn_index(&mut self) {
        let letter = self.job.machine.rotary.letter;
        self.unclamp_axis();
        self.event.clear();
        // Without an index block, a rapid of the rotary axis alone turns it,
        // so that the Setup is never cut at the old angle.
        let block = self.has("rotary_index");
        if let Some(Val::Num(v)) = self.base.get(letter.index()).cloned() {
            let w = self.nearest_a(v + self.wind);
            self.a_at = Some(w);
            let word = if block {
                letter.index()
            } else {
                letter.as_str()
            };
            self.event.insert(word, Val::Num(w));
        }
        if block {
            self.block("rotary_index");
        } else {
            self.render("rapid", true);
            self.prev_event = Some("rapid".to_owned());
        }
        self.event.clear();
        self.clamp_axis();
        self.update_state_cx();
    }

    fn provenance(&mut self) {
        let p = &self.job.provenance;
        let mut body = vec![format!("FluutCAM {}", env!("CARGO_PKG_VERSION"))];
        if !self.job.project_name.is_empty() {
            body.push(format!("Project: {}", self.job.project_name));
        }
        body.push(format!("Post: {}", p.post_id));
        if !p.layers.is_empty() {
            body.push(format!("Layers: {}", p.layers.join(", ")));
        }
        if !p.hash.is_empty() {
            body.push(format!("Post hash: {}", p.hash));
        }
        for c in &p.changed {
            body.push(format!("Changed built-in {}: {}", c.kind, c.id));
        }
        for b in body {
            for line in self.comment_lines(&b, false) {
                self.push_line(line, false, false);
            }
        }
    }

    /// The Setup's values; refused when the post cannot write its work
    /// offset (#82). The offset is written in the post's form.
    fn setup_values(&mut self, si: usize, s: &SetupJob) -> Result<(), EmitError> {
        let offsets = &self.cp.post.work_offsets;
        let Some(offset) = offsets.find(&s.work_offset) else {
            return Err(EmitError::Refused {
                setup: s.name.clone(),
                toolpath: None,
                capability: Capability::WorkOffsets,
                what: format!(
                    "the work offset \"{}\" is not one this post can write (it offers: {}); \
                     choose one of them for the Setup",
                    s.work_offset,
                    offsets.describe()
                ),
            });
        };
        let text = |v: &str| Val::Text(v.to_owned());
        self.base.insert("SETUP_NAME", text(&s.name));
        self.base.insert("WORK_OFFSET", text(&offset));
        let index_a = s.index_a.map(|a| self.a_word(a));
        let letter = self.job.machine.rotary.letter;
        for l in RotaryLetter::ALL {
            match index_a.filter(|_| l == letter) {
                Some(a) => self.base.insert(l.index(), Val::Num(a)),
                None => self.base.remove(l.index()),
            };
        }
        let cx = &mut self.cx;
        cx.insert("setup.name".into(), Value::Str(s.name.clone()));
        cx.insert("setup.kind".into(), Value::Str(s.kind.as_str().into()));
        cx.insert("setup.index".into(), Value::Num(si as f64 + 1.0));
        for l in RotaryLetter::ALL {
            let a = index_a.filter(|_| l == letter).unwrap_or(0.0);
            let key = format!("setup.{}", l.index().to_ascii_lowercase());
            cx.insert(key, Value::Num(a));
        }
        cx.insert("setup.work_offset".into(), Value::Str(offset));
        Ok(())
    }

    fn toolpath_values(&mut self, ti: usize, tp: &ToolpathJob) {
        let u = self.unit;
        let t = &tp.tool;
        self.base.insert("T", Val::Num(t.number as f64));
        self.base.insert("TOOLNAME", Val::Text(t.name.clone()));
        self.base.insert("TDIA", Val::Num(t.diameter * u));
        self.base
            .insert("S", Val::Num(self.rpm_in_range(tp.spindle_rpm).0));
        self.base.insert("SAFEZ", Val::Num(tp.safe_z * u));
        self.base
            .insert("TOOLPATH_NAME", Val::Text(tp.name.clone()));
        self.base.insert("FP", Val::Num(tp.feeds.plunge * u));
        self.base.insert("FC", Val::Num(tp.feeds.cut * u));
        let cx = &mut self.cx;
        cx.insert("tool.number".into(), Value::Num(t.number as f64));
        cx.insert("tool.name".into(), Value::Str(t.name.clone()));
        cx.insert("tool.diameter".into(), Value::Num(t.diameter));
        cx.insert("tool.corner_radius".into(), Value::Num(t.corner_radius));
        cx.insert("toolpath.name".into(), Value::Str(tp.name.clone()));
        cx.insert("toolpath.type".into(), Value::Str(tp.kind.clone()));
        cx.insert("toolpath.index".into(), Value::Num(ti as f64 + 1.0));
        cx.insert("state.first_tool".into(), Value::Bool(self.tool.is_none()));
    }

    fn stop_spindle_and_coolant(&mut self) {
        self.spindle_stopped = false;
        if self.coolant != Coolant::Off {
            self.block("coolant_off");
            self.coolant = Coolant::Off;
        }
        if self.spindle.is_some() {
            if self.cp.post.spindle.controlled {
                if !self.cp.post.declares_block("spindle_off") {
                    self.fall_back(
                        WarningKind::SpindleCodesDropped,
                        Reason::msg("post-reason-no-spindle-off-block"),
                    );
                }
                self.block("spindle_off");
                self.spindle = None;
            } else {
                self.spindle = None;
                self.update_state_cx();
                self.spindle_prompt();
            }
        }
        self.update_state_cx();
    }

    /// Starts the spindle at the speed in `[S]` (#83): the `spindle_on`
    /// block, then the post's start delay as a dwell. A controller that
    /// does not switch the spindle gets the `spindle_prompt` block instead.
    fn start_spindle(&mut self) {
        self.spindle_stopped = false;
        let post = &self.cp.post;
        if !post.spindle.controlled {
            self.spindle_prompt();
            return;
        }
        if !post.declares_block("spindle_on") {
            self.fall_back(
                WarningKind::SpindleCodesDropped,
                Reason::msg("post-reason-no-spindle-on-block"),
            );
            return;
        }
        self.block("spindle_on");
        let delay = match self.cp.option(SPINDLE_START_DELAY) {
            Some(OptionValue::Num(d)) => *d,
            _ => 0.0,
        };
        if delay > 0.0 {
            self.dwell(delay, "post-reason-start-delay-no-dwell");
        }
    }

    /// Starts the spindle again after a stop that may have stopped it
    /// (`restart_after_stop`), before what may cut.
    fn restart_spindle(&mut self) {
        if self.spindle_stopped {
            self.start_spindle();
        }
    }

    /// The stop that asks the operator to start or stop the spindle, where
    /// the program cannot (`state.spindle_on` says which); without one, the
    /// start or stop is left out, with a warning.
    fn spindle_prompt(&mut self) {
        if self.has("spindle_prompt") {
            self.block("spindle_prompt");
        } else {
            self.fall_back(
                WarningKind::SpindleCodesDropped,
                Reason::msg("post-reason-spindle-not-controlled"),
            );
        }
    }

    /// `rpm` within the post's spindle range, and why it changed, if it
    /// did. A speed of 0 is left alone: it starts nothing.
    fn rpm_in_range(&self, rpm: f64) -> (f64, Option<Reason>) {
        let sp = &self.cp.post.spindle;
        if sp.max_rpm > 0.0 && rpm > sp.max_rpm {
            let max = self.plain(sp.max_rpm);
            (
                sp.max_rpm,
                Some(Reason::with("post-reason-spindle-max", "max", max)),
            )
        } else if sp.min_rpm > 0.0 && rpm > 0.0 && rpm < sp.min_rpm {
            let min = self.plain(sp.min_rpm);
            (
                sp.min_rpm,
                Some(Reason::with("post-reason-spindle-min", "min", min)),
            )
        } else {
            (rpm, None)
        }
    }

    /// The coolant a toolpath gets (#83): its own, or off, with a warning,
    /// where the post cannot switch that kind on.
    fn coolant_for(&mut self, want: Coolant) -> Coolant {
        let kind = match want {
            Coolant::Off => return Coolant::Off,
            Coolant::Flood => CoolantKind::Flood,
            Coolant::Mist => CoolantKind::Mist,
        };
        let why = if !self.cp.post.coolant.kinds.contains(&kind) {
            Some(match kind {
                CoolantKind::Flood => "post-reason-coolant-flood",
                CoolantKind::Mist => "post-reason-coolant-mist",
            })
        } else if !self.cp.post.declares_block("coolant_on") {
            Some("post-reason-no-coolant-block")
        } else {
            None
        };
        match why {
            Some(why) => {
                self.fall_back(WarningKind::CoolantDropped, Reason::msg(why));
                Coolant::Off
            }
            None => want,
        }
    }

    /// `v` as a plain number for a message: up to three decimals, no
    /// trailing zeros, a point for the decimal.
    fn plain(&self, v: f64) -> String {
        format_number(v, &WordFmt::default(), ".")
    }

    /// `seconds` within the post's dwell range, with a warning where it
    /// changed (#83).
    fn dwell_in_range(&mut self, seconds: f64) -> f64 {
        let d = &self.cp.post.dwell;
        let (max, min) = (d.max, d.min);
        if max > 0.0 && seconds > max {
            let m = self.plain(max);
            self.fall_back(
                WarningKind::DwellsClamped,
                Reason::with("post-reason-dwell-max", "max", m),
            );
            max
        } else if min > 0.0 && seconds > 0.0 && seconds < min {
            let m = self.plain(min);
            self.fall_back(
                WarningKind::DwellsClamped,
                Reason::with("post-reason-dwell-min", "min", m),
            );
            min
        } else {
            seconds
        }
    }

    /// `feed` (mm/min) at most the post's highest feed, with a warning
    /// where it changed (#83).
    fn feed_in_range(&mut self, feed: f64) -> f64 {
        let max = self.cp.post.feed.max;
        if max > 0.0 && feed > max {
            let m = self.plain(max);
            self.fall_back(
                WarningKind::FeedsClamped,
                Reason::with("post-reason-feed-max", "max", m),
            );
            max
        } else {
            feed
        }
    }

    fn toolpath(&mut self, si: usize, ti: usize, tp: &ToolpathJob) -> Result<(), EmitError> {
        self.in_toolpath = Some((si, ti));
        let r = self.toolpath_body(si, ti, tp);
        self.in_toolpath = None;
        r
    }

    /// Before the stop where the operator sets a work zero again (#194): a
    /// comment that says which one, with the spindle and coolant off. A post
    /// that leaves the stop out cannot write such a program.
    fn zero_stop(&mut self, si: usize, ti: usize) -> Result<(), EmitError> {
        let job = self.job;
        // The next Setup that cuts, if no other stop comes before that.
        let rest = job.setups[si..].iter().enumerate().flat_map(|(k, s)| {
            let from = if k == 0 { ti + 1 } else { 0 };
            s.toolpaths[from..].iter().map(move |t| (s, t))
        });
        let is_stop = |t: &ToolpathJob| {
            let mut segments = t.result.segments();
            segments.any(|g| matches!(g, Segment::Marker { kind } if *kind == MarkerKind::Stop))
        };
        let next = rest.into_iter().find(|(_, t)| moves(t) || is_stop(t));
        let Some((next, _)) = next.filter(|(s, t)| moves(t) && s.new_zero) else {
            return Ok(());
        };
        // A stop between two toolpaths of the Setup is not the one.
        let own = &job.setups[si];
        if std::ptr::eq(own, next) && own.toolpaths[..ti].iter().any(moves) {
            return Ok(());
        }
        if !self.has("manual_nc") {
            return Err(EmitError::Refused {
                setup: own.name.clone(),
                toolpath: Some(own.toolpaths[ti].name.clone()),
                capability: Capability::ManualNc,
                what: format!(
                    "Setup \"{}\" needs the work zero of {} set again at a stop, and the post has \
                     no `manual_nc` block to write the stop; make a program for each Setup",
                    next.name, next.work_offset
                ),
            });
        }
        self.stop_spindle_and_coolant();
        let name = self.user_text("SETUP_NAME", &next.name);
        let text = format!("Set the work zero of {} for {name}", next.work_offset);
        for line in self.comment_lines(&text, true) {
            self.engine_line(line);
        }
        Ok(())
    }

    /// Counts a fallback of `kind` in the toolpath being written.
    fn fall_back(&mut self, kind: WarningKind, reason: Reason) {
        self.fallbacks.record(kind, self.in_toolpath, reason);
    }

    fn toolpath_body(&mut self, si: usize, ti: usize, tp: &ToolpathJob) -> Result<(), EmitError> {
        let job = self.job;
        let setup = &job.setups[si];
        // A toolpath of markers only (`manual_nc`) emits its blocks and
        // nothing else: no tool change, spindle or toolpath blocks.
        if !moves(tp) {
            // What the operator does at a stop may need the part turned.
            self.turn_that_waits();
            for seg in tp.result.segments() {
                if let Segment::Marker { kind } = seg {
                    if *kind == MarkerKind::Stop {
                        self.zero_stop(si, ti)?;
                    }
                    self.marker(kind);
                }
            }
            return Ok(());
        }
        self.toolpath_values(ti, tp);
        let setup_name = self.job.setups.get(si).map_or("", |s| s.name.as_str());
        let err = |r: Refusal| EmitError::Refused {
            setup: setup_name.to_owned(),
            toolpath: Some(tp.name.clone()),
            capability: r.capability,
            what: r.what.into_owned(),
        };
        self.run_from = (si, ti);
        if self.tool != Some(tp.tool.number) {
            if let Some(what) = self.unwritable_style() {
                return Err(EmitError::Refused {
                    setup: setup_name.to_owned(),
                    toolpath: Some(tp.name.clone()),
                    capability: Capability::ToolChange,
                    what,
                });
            }
            let length = self.length_at_change();
            self.stop_spindle_and_coolant();
            match (self.style, self.tool) {
                (ToolChangeStyle::OneFilePerTool, None) => {}
                (ToolChangeStyle::OneFilePerTool, Some(prev)) => {
                    self.new_tool_file(prev, setup);
                }
                (ToolChangeStyle::Pause, None) => {
                    let name = self.user_text("TOOLNAME", &tp.tool.name);
                    let text = format!("Tool T{}: {name}", tp.tool.number);
                    for line in self.comment_lines(&text, true) {
                        self.engine_line(line);
                    }
                }
                (ToolChangeStyle::Pause, Some(_)) => {
                    self.pause_for_tool();
                    self.place = Standing::Unknown;
                }
                (ToolChangeStyle::M6TouchOff | ToolChangeStyle::M6ToolTable, _) => {
                    self.block("tool_change");
                    self.place = Standing::Unknown;
                }
            }
            if length == LengthAtChange::Offset {
                self.apply_tool_length(tp.tool.number);
            }
            self.tool = Some(tp.tool.number);
            self.tool_name = tp.tool.name.clone();
        } else if self.no_zero_in(setup) {
            // Its Z zero is that of another work offset (#180).
            if !self.has("tool_probe") {
                return Err(err(refuse(
                    Capability::ToolLength,
                    format!(
                        "T{} has its Z zero in another work offset, and the post has no \
                         `tool_probe` block to ask for it in {}; use one work offset for both \
                         Setups, or make a program for each",
                        tp.tool.number, setup.work_offset
                    ),
                )));
            }
            self.stop_spindle_and_coolant();
            self.reprobe_z();
            self.place = Standing::Unknown;
        }
        self.zero_is_set(setup, tp.tool.number);
        let (rpm, clamped) = self.rpm_in_range(tp.spindle_rpm);
        if let Some(why) = clamped {
            self.fall_back(WarningKind::SpindleSpeedsClamped, why);
        }
        if self.spindle != Some(rpm) {
            self.spindle = Some(rpm);
            self.update_state_cx();
            self.start_spindle();
        }
        self.restart_spindle();
        let coolant = self.coolant_for(tp.coolant);
        if self.coolant != coolant {
            let off = coolant == Coolant::Off;
            if off {
                self.block("coolant_off");
            }
            self.coolant = coolant;
            self.update_state_cx();
            if !off {
                self.block("coolant_on");
            }
        }
        self.check_linear_only(tp).map_err(err)?;
        self.block("toolpath_start");
        // The result starts where the tool must be (D10 §4.7): rapid there
        // first, so the first move never runs from wherever the tool change
        // left the tool.
        self.cuts_turning = tp.result.segments().any(turns_while_cutting);
        if let Some(start) = tp.result.segments().find_map(Segment::start).copied() {
            self.go_to_start(setup, &start, None);
        }
        for (pi, pass) in tp.result.passes().iter().enumerate() {
            let max = self.cp.post.output.max_file_size;
            if max > 0
                && self.bytes > max
                && self.cycle_open.is_none()
                && !self.descent_left
                && self.comp.is_none()
                && matches!(self.prev_event.as_deref(), Some("rapid" | "retract"))
            {
                // The new moves belong to the pass that follows.
                self.at = Some((si, ti, pi, 0));
                let first = tp.result.segments().find_map(Segment::start).copied();
                let start = pass.segments.first().and_then(Segment::start).copied();
                self.split_file(setup, first.map(|f| f.xyz.z()), start);
            }
            if pass.comp != self.comp {
                let need = match pass.comp {
                    Some(CompSide::Left) => "cutter_comp_left",
                    Some(CompSide::Right) => "cutter_comp_right",
                    None => "cutter_comp_off",
                };
                // One that cannot be switched off again is no use either.
                if !self.has(need) || !self.has("cutter_comp_off") {
                    return Err(err(refuse(
                        Capability::CutterComp,
                        "controller compensation needs the post's cutter_comp blocks",
                    )));
                }
                if pass.comp.is_some() {
                    self.restart_spindle();
                }
                self.set_comp(pass.comp);
            }
            for (gi, seg) in pass.segments.iter().enumerate() {
                self.at = Some((si, ti, pi, gi));
                let next = pass.segments.get(gi + 1).or_else(|| {
                    let next = tp.result.passes().get(pi + 1)?;
                    (pass.comp.is_none() && next.comp.is_none())
                        .then(|| next.segments.first())
                        .flatten()
                });
                self.next_cycle = match next {
                    Some(Segment::Cycle { at, cycle, .. }) => Some((*at, *cycle)),
                    _ => None,
                };
                // After a stop inside the toolpath: back to where it goes on.
                if self.place == Standing::Unknown
                    && self.comp.is_none()
                    && let Some(start) = seg.start()
                {
                    self.restart_spindle();
                    let first = tp.result.segments().find_map(Segment::start);
                    self.go_to_start(setup, &start.clone(), first.map(|f| f.xyz.z()));
                }
                self.segment(tp, seg).map_err(err)?;
            }
            if pass.comp.is_some() {
                self.end_comp(tp, pi);
            }
        }
        self.close_cycle(false);
        self.leave_inverse_time();
        self.at = None;
        self.clamp_axis();
        self.cuts_turning = false;
        self.block("toolpath_end");
        Ok(())
    }

    fn segment(&mut self, tp: &ToolpathJob, seg: &Segment) -> Result<(), Refusal> {
        // A turn at a machine with a clamp ends the cycle: the axis is let go
        // before it.
        let lets_go = self.turns(seg) && self.has_clamp();
        if let (Some(c), Segment::Line { a, b, m }) = (&self.cycle_open, seg)
            && !lets_go
            && m.motion == Motion::Rapid
            && a.xyz.z().min(b.xyz.z()) >= c.retract_z - 1e-9
        {
            self.pending_links.push(*b);
            return Ok(());
        }
        if !matches!(seg, Segment::Cycle { .. }) {
            // A rapid straight up from the hole starts as well from the
            // height a G98 cycle returned to.
            let up = match (&self.cycle_hole, &self.cycle_open, seg) {
                (Some(h), Some(c), Segment::Line { b, m, .. }) => {
                    (m.motion == Motion::Rapid || m.feed == FeedRef::Rapid)
                        && same_xy(h, b)
                        && b.xyz.z() >= c.retract_z - SAME
                }
                _ => false,
            };
            self.close_cycle(!up);
        }
        if !matches!(seg, Segment::Marker { .. }) {
            self.restart_spindle();
        }
        if self.leaves_descent(seg) {
            self.descent_left = true;
            return Ok(());
        }
        // Only a turn is written in inverse time: a manual NC item's own code
        // must find G94, and so must the operator at a stop (#116).
        if !matches!(seg, Segment::Rotary { .. }) && !turns_while_cutting(seg) {
            self.leave_inverse_time();
        }
        self.clamp_for(seg);
        match seg {
            Segment::Line { a, b, m } if turns_while_cutting(seg) => self.rotary(tp, a, b, m),
            Segment::Line { a, b, m } => {
                let event = self.classify_line(a, b, m.motion, m.feed);
                let feed = tp.feeds.get(m.feed);
                let max = self.cp.post.output.max_segment_length;
                let len = b.xyz.distance(a.xyz);
                let n = if max > 0.0 && len > max {
                    (len / max).ceil() as usize
                } else {
                    1
                };
                for k in 1..=n {
                    let p = if k == n {
                        *b
                    } else {
                        lerp(a, b, k as f64 / n as f64)
                    };
                    self.motion(event, &p, feed, Vec::new());
                }
                Ok(())
            }
            Segment::Arc { .. } | Segment::Helix { .. } => self.arc(tp, seg),
            Segment::Spline { .. } => {
                self.fall_back(
                    WarningKind::SplinesAsLines,
                    Reason::msg("post-reason-splines"),
                );
                self.linear(tp, seg)
            }
            Segment::Rotary { a, b, m, .. } => self.rotary(tp, a, b, m),
            Segment::Cycle { at, cycle, m } => self.cycle(tp, at, cycle, m),
            Segment::Marker { kind } => {
                self.marker(kind);
                Ok(())
            }
        }
    }

    fn set_comp(&mut self, side: Option<CompSide>) {
        if self.comp.is_some() {
            self.block("cutter_comp_off");
        }
        match side {
            Some(CompSide::Left) => self.block("cutter_comp_left"),
            Some(CompSide::Right) => self.block("cutter_comp_right"),
            None => {}
        }
        self.comp = side;
    }

    /// Ends the compensation of pass `pi` (#198). The tool stands beside the
    /// programmed point, and the control takes it back there with a move
    /// after `cutter_comp_off`: LinuxCNC with the next one of any kind, also
    /// one along Z alone, others with the next one in X or Y. So the tool
    /// first goes up along Z alone, while the compensation is still on: that
    /// is straight up on both. Then it goes across, at that height.
    ///
    /// Up is to the end of the retract that follows. Where none does, it is
    /// to the start height of the toolpath, and what follows at depth is
    /// reached by a plunge at the programmed point.
    fn end_comp(&mut self, tp: &ToolpathJob, pi: usize) {
        let passes = tp.result.passes();
        let end = passes[pi].segments.iter().rev().find_map(Segment::end);
        let Some(end) = end.copied() else {
            self.set_comp(None);
            return;
        };
        let next = passes[pi + 1..].iter().flat_map(|p| &p.segments);
        let next = next.clone().find(|s| s.start().is_some());
        let z = end.xyz.z();
        if let Some(Segment::Line { b, .. }) = next
            && b.xyz.z() > z
            && same_xy(&end, b)
        {
            // The retract itself then goes across.
            self.rapid_to(None, Some(b.xyz.z()));
            self.set_comp(None);
            return;
        }
        let up = tp.safe_z.max(z);
        if up > z {
            self.rapid_to(None, Some(up));
        }
        self.set_comp(None);
        if next.is_none() {
            self.place = Standing::Up;
            return;
        }
        self.rapid_to(Some(&end), None);
        if up > z {
            let feed = tp.feeds.get(FeedRef::Plunge);
            self.motion("feed", &end, feed, Vec::new());
        }
    }

    /// A rotary move (spec 05 §5.7): split above `max_angle_per_line`, and
    /// each line's F written per `feed.rotary_method`. F comes from the time
    /// the toolpath means for the line: the way of the tool tip on the part,
    /// between the positions as they are written, at the toolpath's feed
    /// (#116).
    fn rotary(
        &mut self,
        tp: &ToolpathJob,
        a: &AxisPos,
        b: &AxisPos,
        m: &MotionInfo,
    ) -> Result<(), Refusal> {
        let post = &self.cp.post;
        if !post.rotary.enabled {
            return Err(refuse(
                Capability::Rotary,
                "rotary moves need a post with rotary.enabled",
            ));
        }
        let feed = cutting_feed(tp, m);
        // Where the toolpath has the axis after this move: the moves after it
        // count from there, and not from the shorter turn.
        let meant = b.a;
        let (a, b) = match feed {
            None => self.shorter_turn(a, b),
            Some(_) => (*a, *b),
        };
        let (a, b) = (&a, &b);
        let ends = self.turn_ends(a, b);
        let Some(feed) = feed else {
            for p in &ends {
                self.motion("rapid", p, None, Vec::new());
            }
            // The turn the axis took stays for the moves after it. A plunge
            // that follows at once would turn it back while it cuts (#218).
            if let (true, Some(at), Some(to)) =
                (self.job.machine.rotary.takes_nearest(), self.a_at, meant)
            {
                self.wind = 360.0 * ((at - self.a_word(to)) / 360.0).round();
            }
            // The next linear move restates its feed through feed_change.
            self.feed = None;
            return Ok(());
        };
        if !(feed > 0.0 && feed.is_finite()) {
            return Err(refuse(
                Capability::RotaryFeed,
                "a cut that turns the rotary axis needs a feed above 0",
            ));
        }
        let method = post.feed.rotary_method;
        let scale = post.words.get("F").map_or(1.0, |w| w.scale);
        // The axis' highest speed, rev/min, and with its margin, degrees per
        // minute (#118).
        let limit = self.job.machine.rotary.max_rpm.filter(|v| *v > 0.0);
        let slowest = limit.map(|rpm| rpm * 360.0 * SPEED_MARGIN);
        let mut from = *a;
        for p in &ends {
            let t = self.turn_as_written(&from, p);
            from = *p;
            // Rounded to the post's decimals it goes nowhere: the next line
            // starts where this one would have, and makes its way too.
            let Some(mut minutes) = t.minutes(feed) else {
                continue;
            };
            // A line does not turn the axis faster than its highest speed:
            // it takes the time that speed needs, where that is longer.
            let mut limited = false;
            if let Some(dpm) = slowest.filter(|_| t.angle > 0.0) {
                let least = t.angle / dpm;
                if minutes < least {
                    minutes = least;
                    limited = true;
                }
            }
            let f = match method {
                // Not a feed in the post's units: its scale does not apply.
                RotaryMethod::InverseTime => 1.0 / minutes / scale,
                RotaryMethod::Degrees if t.angle > 0.0 && t.linear > 0.0 => {
                    return Err(refuse(
                        Capability::RotaryFeed,
                        "a cut turns the rotary axis and moves X, Y or Z at once, and the post \
                         writes its feed in degrees per minute (feed.rotary_method = \
                         \"degrees\"): the controller would read that as units per minute along \
                         X, Y and Z, and turn the axis far too fast; set feed.rotary_method = \
                         \"inverse_time\" in the post",
                    ));
                }
                RotaryMethod::Degrees if t.angle > 0.0 => t.angle / minutes,
                // The controller counts this feed along X, Y and Z where one
                // of them moves, else in degrees per minute: the line takes
                // as long as that says, so the feed is lowered where that
                // would turn the axis too fast.
                RotaryMethod::LinearOnly => {
                    let f = feed * self.unit;
                    let takes = if t.linear > 0.0 {
                        t.linear / feed
                    } else if t.angle > 0.0 {
                        t.angle / f
                    } else {
                        0.0
                    };
                    match slowest {
                        Some(dpm) if t.angle > 0.0 && t.angle / dpm > takes => {
                            limited = true;
                            f * takes / (t.angle / dpm)
                        }
                        _ => f,
                    }
                }
                RotaryMethod::Degrees => feed * self.unit,
            };
            if let (true, Some(rpm)) = (limited, limit) {
                self.fall_back(
                    WarningKind::RotarySpeedLimited,
                    Reason::with("post-reason-rotary-speed-limited", "limit", rpm_text(rpm)),
                );
            }
            if method == RotaryMethod::InverseTime {
                if !self.inverse_time {
                    self.push_line("G93".into(), false, true);
                    self.inverse_time = true;
                }
                // Inverse time needs F on every line that cuts (RS-274/NGC
                // 3.5.19).
                self.last_word.remove("F");
                self.last_word.remove("FI");
            }
            let mut extra = vec![("F", Val::Num(f))];
            self.keep_digits("F", f);
            if method == RotaryMethod::InverseTime {
                extra.push(("FI", Val::Num(1.0 / minutes)));
                self.keep_digits("FI", 1.0 / minutes);
            }
            self.motion("rotary", p, None, extra);
            self.dec_override.clear();
        }
        // The next linear move restates its feed through feed_change.
        self.feed = None;
        Ok(())
    }

    /// A rapid that turns the rotary axis from `a` to `b`, where the axis
    /// stands (not where the path last was) and the way that is the shorter
    /// turn, on an axis that takes the nearest angle (#120): the same two
    /// positions, with the start and the end angle moved by whole turns.
    fn shorter_turn(&self, a: &AxisPos, b: &AxisPos) -> (AxisPos, AxisPos) {
        let (true, Some(at), Some(to)) = (self.job.machine.rotary.takes_nearest(), self.a_at, b.a)
        else {
            return (*a, *b);
        };
        let sign = if self.job.machine.rotary.reversed {
            -1.0
        } else {
            1.0
        };
        // The path angle the axis stands at.
        let here = sign * (at - self.wind);
        let k = whole_turns(sign * (to - here));
        (
            AxisPos {
                a: Some(here),
                ..*a
            },
            AxisPos {
                a: Some(to - sign * 360.0 * k),
                ..*b
            },
        )
    }

    /// The ends of the lines a turn from `a` to `b` is written as: each
    /// turns at most `rotary.max_angle_per_line`.
    fn turn_ends(&self, a: &AxisPos, b: &AxisPos) -> Vec<AxisPos> {
        let turn = |x: Option<f64>, y: Option<f64>| (y.unwrap_or(0.0) - x.unwrap_or(0.0)).abs();
        let angle = turn(a.a, b.a).max(turn(a.b, b.b));
        let n = ((angle / self.cp.post.rotary.max_angle_per_line) - 1e-9)
            .ceil()
            .max(1.0) as usize;
        let mut ends: Vec<AxisPos> = (1..n).map(|k| lerp(a, b, k as f64 / n as f64)).collect();
        ends.push(*b);
        ends
    }

    /// The line from `a` to `b` as the controller runs it: between the
    /// positions rounded to the post's decimals.
    fn turn_as_written(&self, a: &AxisPos, b: &AxisPos) -> Turn {
        let words = &self.cp.post.words;
        let round = |key: &str, v: f64, u: f64| match words.get(key) {
            Some(f) => as_written(v * u, f, f.decimals) / u,
            None => v,
        };
        let at = |p: &AxisPos| AxisPos {
            xyz: Point3::new(
                round("X", p.xyz.x(), self.unit),
                round("Y", p.xyz.y(), self.unit),
                round("Z", p.xyz.z(), self.unit),
            ),
            a: p.a
                .map(|v| round(self.job.machine.rotary.letter.as_str(), v, 1.0)),
            b: p.b,
        };
        let (a, b) = (at(a), at(b));
        Turn {
            tip: turned_length(&a, &b),
            linear: a.xyz.distance(b.xyz),
            angle: (b.a.unwrap_or(0.0) - a.a.unwrap_or(0.0)).abs(),
        }
    }

    /// Gives the feed word `key` as many decimals for this move as the
    /// number `v` needs to be within 0.1 % of itself (#116). A slow move in
    /// inverse time has an F far below 1.
    fn keep_digits(&mut self, key: &'static str, v: f64) {
        let units = self.cp.post.output.units;
        let fmt = match self.cp.post.words.get(key) {
            Some(f) => f.clone(),
            None => WordFmt {
                decimals: units.decimals(),
                ..WordFmt::default()
            },
        };
        let mut d = fmt.decimals;
        while (as_written(v, &fmt, d) - v).abs() > 1e-3 * v.abs() && d < MAX_FEED_DECIMALS {
            d += 1;
        }
        if d > fmt.decimals {
            self.dec_override.insert(key, d);
        }
    }

    /// `feed.rotary_method = "linear_only"` (imported posts) writes the
    /// feed as it is, and the controller counts it along X, Y and Z alone
    /// where one of them moves, else in degrees per minute. Refuses the
    /// toolpath where a cut would run more than [`TOO_FAST`] times faster
    /// than it means, and warns where one runs faster at all (#116).
    fn check_linear_only(&mut self, tp: &ToolpathJob) -> Result<(), Refusal> {
        let post = &self.cp.post;
        if !post.rotary.enabled || post.feed.rotary_method != RotaryMethod::LinearOnly {
            return Ok(());
        }
        // The fastest turn asked for and the one meant, rev/min, of the cuts
        // above each limit, and how many there are.
        let mut over = [(FASTER, 0.0, 0.0, 0), (TOO_FAST, 0.0, 0.0, 0)];
        for seg in tp.result.segments().filter(|s| turns_while_cutting(s)) {
            let (Some(a), Some(b), Some(m)) = (seg.start(), seg.end(), seg.motion()) else {
                continue;
            };
            let Some(feed) = cutting_feed(tp, m).filter(|f| *f > 0.0) else {
                continue;
            };
            let mut from = *a;
            for p in self.turn_ends(a, b) {
                let t = self.turn_as_written(&from, &p);
                from = p;
                let Some(meant) = t.minutes(feed).filter(|_| t.angle > 0.0) else {
                    continue;
                };
                let takes = if t.linear > 0.0 {
                    t.linear / feed
                } else {
                    t.angle / (feed * self.unit)
                };
                let asked = t.angle / 360.0 / takes;
                for (limit, worst, right, count) in &mut over {
                    if meant > takes * *limit {
                        *count += 1;
                        if asked > *worst {
                            (*worst, *right) = (asked, t.angle / 360.0 / meant);
                        }
                    }
                }
            }
        }
        let [(_, asked, meant, count), (_, far_asked, far_meant, far)] = over;
        if far > 0 {
            return Err(refuse(
                Capability::RotaryFeed,
                format!(
                    "the post writes the feed of a rotary cut as it is (feed.rotary_method = \
                     \"linear_only\"), and the controller does not count the turn in it: a cut \
                     would turn the axis at {} rev/min, where {} rev/min is meant; set \
                     feed.rotary_method = \"inverse_time\" in the post",
                    rpm_text(far_asked),
                    rpm_text(far_meant)
                ),
            ));
        }
        for _ in 0..count {
            self.fall_back(
                WarningKind::RotaryCutsFaster,
                Reason::Message {
                    id: "post-reason-rotary-linear-only",
                    args: vec![("asked", rpm_text(asked)), ("meant", rpm_text(meant))],
                },
            );
        }
        Ok(())
    }

    fn leave_inverse_time(&mut self) {
        if self.inverse_time {
            self.push_line("G94".into(), false, true);
            self.inverse_time = false;
            self.feed = None;
            self.last_word.remove("F");
        }
    }

    /// The plane the post's canned cycles return to (#86).
    fn cycle_return(&self) -> CycleReturn {
        match self.cp.option(CYCLE_RETURN) {
            Some(OptionValue::Text(t)) if t == CycleReturn::Initial.as_str() => {
                CycleReturn::Initial
            }
            _ => CycleReturn::RPlane,
        }
    }

    /// The lines the post writes for cycle `c`: those whose conditions hold.
    fn cycle_lines(&self, c: &CycleParams) -> Vec<&'a CompiledLine> {
        let cx = CycleContext { cx: &self.cx, c };
        let holds = |l: &&CompiledLine| {
            l.when
                .as_ref()
                .is_none_or(|w| w.eval(&cx as &dyn Context) == Value::Bool(true))
        };
        let cp = self.cp;
        let lines = cp.blocks.get(cycle_name(c.kind).block());
        lines.into_iter().flatten().filter(holds).collect()
    }

    /// The controller makes cycle `c` itself: the post has lines for it
    /// that send the tool down. A dwell they cannot write is one the
    /// controller would leave out, so the cycle is expanded instead; a tap,
    /// which cannot be, loses its dwell ([`Emitter::cycle`]).
    fn native_cycle(&self, c: &CycleParams) -> bool {
        self.cycle_lines(c).iter().any(|l| l.writes(&["CYCLE_Z"]))
            && (c.kind == CycleKind::Tap || c.dwell_s.is_none() || self.writes_dwell(c))
    }

    fn writes_dwell(&self, c: &CycleParams) -> bool {
        self.cycle_lines(c)
            .iter()
            .any(|l| l.writes(&["CYCLE_P", "CYCLE_P_MS"]))
    }

    /// The block of `kind` is written at every hole.
    fn every_hole(&self, kind: CycleKind) -> bool {
        self.cp.post.cycles.every_hole.contains(&cycle_name(kind))
    }

    /// `seg` is the rapid straight down to the R plane of a cycle that
    /// returns to the height it starts from (G98): the cycle makes that
    /// move itself, and must start above it to return there.
    fn leaves_descent(&self, seg: &Segment) -> bool {
        let (Some((at, c)), Segment::Line { a, b, m }) = (&self.next_cycle, seg) else {
            return false;
        };
        self.cycle_return() == CycleReturn::Initial
            && m.motion == Motion::Rapid
            && self.cycle_open.is_none()
            && !self.every_hole(c.kind)
            && same_xy(a, b)
            && same_place(b, at, c.retract_z)
            && a.xyz.z() > b.xyz.z()
            && !self.turns(seg)
            && self.last_pos.is_some_and(|p| same_place(&p, a, a.xyz.z()))
            && self.native_cycle(c)
    }

    /// What a tapping cycle writes: the feed that fits the thread at the
    /// spindle speed the program writes, and the pitch. Refused where the
    /// two cannot agree, since the tap would tear the thread or break.
    fn tap_words(
        &mut self,
        tp: &ToolpathJob,
        c: &CycleParams,
    ) -> Result<Vec<(&'static str, Val)>, Refusal> {
        let no = |what: String| Err(refuse(Capability::Tapping, what));
        let cp = self.cp;
        let post = &cp.post;
        if !post.spindle.controlled || !self.has("spindle_on") {
            return no(
                "tapping needs a spindle that the program switches, at a known speed \
                 (spindle.controlled, blocks.spindle_on)"
                    .to_owned(),
            );
        }
        let Some(pitch) = tp.tap_pitch.filter(|p| p.is_finite() && *p > 0.0) else {
            return no("the tap has no pitch; set it on the toolpath or the tool".to_owned());
        };
        // The speed the program writes: in the spindle's range, and rounded.
        let fmt = post.words.get("S").cloned().unwrap_or_default();
        let rpm = as_written(self.rpm_in_range(tp.spindle_rpm).0, &fmt, fmt.decimals);
        if rpm.is_nan() || rpm <= 0.0 {
            return no("tapping needs a spindle speed; set it on the toolpath or the tool".into());
        }
        let feed = rpm * pitch;
        let max = post.feed.max;
        if max > 0.0 && feed > max {
            return no(format!(
                "the tap needs a feed of {} mm/min ({} rev/min at a pitch of {} mm), above the \
                 {} mm/min the post allows (feed.max); choose a lower spindle speed",
                self.plain(feed),
                self.plain(rpm),
                self.plain(pitch),
                self.plain(max)
            ));
        }
        let f = match post.cycles.tap_feed {
            TapFeed::PerMinute => feed * self.unit,
            TapFeed::PerRevolution => pitch * self.unit,
        };
        let pitch = pitch * self.unit;
        let depth = c.retract_z - c.depth_z;
        let mut out = Vec::new();
        for (key, v) in [("F", f), ("CYCLE_F", f), ("CYCLE_PITCH", pitch)] {
            let fmt = post.words.get(key).cloned().unwrap_or_default();
            let fits = |d: u32| (as_written(v, &fmt, d) / v - 1.0).abs() * depth <= TAP_TOLERANCE;
            let Some(d) = (fmt.decimals..=fmt.decimals.max(6)).find(|&d| fits(d)) else {
                return no(format!(
                    "the post cannot write {v} closely enough for the thread (words.{key})"
                ));
            };
            self.dec_override.insert(key, d);
            out.push((key, Val::Num(v)));
        }
        Ok(out)
    }

    /// A drilling cycle: native when the post has the kind's block, else
    /// expanded into moves (D10 §5).
    fn cycle(
        &mut self,
        tp: &ToolpathJob,
        at: &AxisPos,
        c: &CycleParams,
        m: &MotionInfo,
    ) -> Result<(), Refusal> {
        self.descent_left = false;
        let feed = tp.feeds.get(m.feed).or(Some(tp.feeds.plunge));
        if !self.native_cycle(c) {
            self.close_cycle(true);
            return self.expand_cycle(tp, at, c, feed);
        }
        let tap = c.kind == CycleKind::Tap;
        let every_hole = self.every_hole(c.kind);
        let returns = if every_hole {
            CycleReturn::RPlane
        } else {
            self.cycle_return()
        };
        // The controller goes to the next hole straight, at the plane it
        // returns to. A link the toolpath makes any other way ends the cycle
        // and is written as it is (#99).
        let (r, level) = (c.retract_z, self.cycle_level);
        let point = !every_hole
            && self.cycle_open == Some(*c)
            && self
                .cycle_hole
                .is_some_and(|from| makes_links(&from, at, r, level, &self.pending_links));
        let event = if point {
            self.pending_links.clear();
            "cycle_point"
        } else {
            if returns == CycleReturn::Initial
                && let [.., p, q] = &self.pending_links[..]
                && same_xy(p, q)
                && same_place(q, at, r)
                && p.xyz.z() > q.xyz.z()
            {
                // The last rapid down to the R plane is the cycle's own.
                self.pending_links.pop();
            }
            self.close_cycle(true);
            self.cycle_level = match returns {
                CycleReturn::RPlane => r,
                CycleReturn::Initial => self.start_level(at, r),
            };
            if every_hole && !self.last_pos.is_some_and(|p| same_place(&p, at, r)) {
                self.motion("rapid", &at_z(at, r), None, Vec::new());
            }
            self.cycle_open = Some(*c);
            cycle_name(c.kind).block()
        };
        let u = self.unit;
        let mut extra = vec![
            ("CYCLE_X", Val::Num(at.xyz.x() * u)),
            ("CYCLE_Y", Val::Num(at.xyz.y() * u)),
            ("CYCLE_Z", Val::Num(c.depth_z * u)),
            ("CYCLE_R", Val::Num(c.retract_z * u)),
        ];
        extra.push(("CYCLE_RETURN", Val::Text(returns.code().into())));
        extra.push(("CYCLE_GAP", Val::Num(peck_gap(tp, c) * u)));
        // A tap goes to its depth at once. The word is for a controller that
        // would else use the peck of an earlier cycle (UCCNC): a whole number
        // above the depth, so that rounding never leaves a second peck.
        match c.peck {
            Some(q) => extra.push(("CYCLE_Q", Val::Num(q * u))),
            None if tap => extra.push(("CYCLE_Q", Val::Num(((r - c.depth_z) * u + 0.01).ceil()))),
            None => {}
        }
        let dwell = match c.dwell_s {
            Some(d) if self.writes_dwell(c) => self.dwell_in_range(d),
            Some(_) => {
                self.fall_back(
                    WarningKind::DwellsDropped,
                    Reason::msg("post-reason-tap-no-dwell"),
                );
                0.0
            }
            None => 0.0,
        };
        extra.push(("CYCLE_P", Val::Num(dwell)));
        extra.push(("CYCLE_P_MS", Val::Num(dwell * 1000.0)));
        self.cycle_hole = Some(*at);
        for path in ["cycle.kind", "cycle.dwell"] {
            self.cx.insert(path.into(), cycle_value(c, path));
        }
        if tap {
            extra.extend(self.tap_words(tp, c)?);
            if self.cp.post.cycles.tap_feed == TapFeed::PerRevolution && !self.per_revolution {
                self.push_line("G95".into(), false, true);
                self.per_revolution = true;
            }
            // Always written with the cycle, and again by the next cut.
            self.last_word.remove("F");
            self.feed = None;
            self.motion(event, &at_z(at, c.depth_z), None, extra);
            self.dec_override.clear();
        } else {
            if let Some(f) = feed {
                // The move's own warning comes with its F word.
                let max = self.cp.post.feed.max;
                let f = if max > 0.0 { f.min(max) } else { f };
                extra.push(("CYCLE_F", Val::Num(f * u)));
            }
            self.motion(event, &at_z(at, c.depth_z), feed, extra);
        }
        self.last_pos = Some(at_z(at, self.cycle_level));
        if every_hole {
            self.close_cycle(false);
        }
        Ok(())
    }

    /// The height a G98 cycle over `at` starts from: where the tool is,
    /// over the hole and at the R plane `r` or above it. Where that is not
    /// known, or the tool is elsewhere, it goes to the R plane first.
    fn start_level(&mut self, at: &AxisPos, r: f64) -> f64 {
        match self.last_pos {
            Some(p) if same_xy(&p, at) && p.xyz.z() >= r - SAME => p.xyz.z(),
            _ => {
                self.motion("rapid", &at_z(at, r), None, Vec::new());
                r
            }
        }
    }

    /// Ends the cycle in effect and writes the links held back. The tool is
    /// at the height the cycle returned to, where the toolpath has it at the
    /// R plane: it goes there first, unless the move that follows (the
    /// first link, else as `back_to_r` says) is straight up from the hole.
    fn close_cycle(&mut self, back_to_r: bool) {
        let hole = self.cycle_hole.take();
        let (Some(c), Some(hole)) = (self.cycle_open.take(), hole) else {
            return;
        };
        self.block("cycle_end");
        // Even where the controller needs no code to end it, the cycle has
        // moved the tool.
        self.after_block();
        if self.per_revolution {
            self.push_line("G94".into(), false, true);
            self.per_revolution = false;
            self.last_word.remove("F");
        }
        self.last_pos = Some(at_z(&hole, self.cycle_level));
        let links = std::mem::take(&mut self.pending_links);
        let back = links.first().map_or(back_to_r, |p| !same_xy(p, &hole));
        if back && self.cycle_level > c.retract_z + SAME {
            self.motion("rapid", &at_z(&hole, c.retract_z), None, Vec::new());
        }
        for p in links {
            self.motion("rapid", &p, None, Vec::new());
        }
    }

    fn expand_cycle(
        &mut self,
        tp: &ToolpathJob,
        at: &AxisPos,
        c: &CycleParams,
        feed: Option<f64>,
    ) -> Result<(), Refusal> {
        let rapid = |e: &mut Self, z: f64| e.motion("rapid", &at_z(at, z), None, Vec::new());
        let cut = |e: &mut Self, z: f64| e.motion("feed", &at_z(at, z), feed, Vec::new());
        rapid(self, c.retract_z);
        match c.kind {
            CycleKind::Tap => {
                return Err(refuse(
                    Capability::Tapping,
                    "tapping needs a post with a native tap cycle",
                ));
            }
            CycleKind::Peck | CycleKind::ChipBreak if c.peck.is_some_and(|q| q > 0.0) => {
                let q = c.peck.unwrap_or(0.0);
                let gap = peck_gap(tp, c);
                let mut reached = c.top_z;
                loop {
                    if reached < c.top_z {
                        rapid(self, reached + gap);
                    }
                    let next = (reached - q).max(c.depth_z);
                    cut(self, next);
                    reached = next;
                    if next <= c.depth_z {
                        break;
                    }
                    if c.kind == CycleKind::Peck {
                        rapid(self, c.retract_z);
                    } else {
                        rapid(self, next + gap);
                    }
                }
            }
            _ => cut(self, c.depth_z),
        }
        if let Some(d) = c.dwell_s {
            self.dwell(d, "post-reason-no-dwell-block");
        }
        if matches!(c.kind, CycleKind::Ream | CycleKind::Bore) {
            cut(self, c.retract_z);
        } else {
            rapid(self, c.retract_z);
        }
        Ok(())
    }

    /// A dwell of `seconds`, in seconds (`[DWELL]`) and milliseconds
    /// (`[DWELL_MS]`), within the post's range. Without a `dwell` block it
    /// is left out, with the warning `missing` (a catalogue id).
    fn dwell(&mut self, seconds: f64, missing: &'static str) {
        if !self.has("dwell") {
            // A no-op dwell is the post's own choice: nothing to report.
            if !self.cp.post.declares_block("dwell") {
                self.fall_back(WarningKind::DwellsDropped, Reason::msg(missing));
            }
            return;
        }
        let seconds = self.dwell_in_range(seconds);
        self.event.clear();
        self.event.insert("DWELL", Val::Num(seconds));
        self.event.insert("DWELL_MS", Val::Num(seconds * 1000.0));
        self.render("dwell", false);
        self.event.clear();
    }

    /// Manual NC items (spec 05 §5.4.1 `manual_nc`): the block's lines can
    /// test `marker.kind`.
    fn marker(&mut self, kind: &MarkerKind) {
        if !self.has("manual_nc") {
            self.fall_back(
                WarningKind::ManualNcDropped,
                Reason::msg("post-reason-no-manual-nc-block"),
            );
            return;
        }
        let (name, comment, dwell) = match kind {
            MarkerKind::Stop => ("stop", None, None),
            MarkerKind::OptionalStop => match self.cp.post.optional_stop.method {
                OptionalStopMethod::Native => ("optional_stop", None, None),
                OptionalStopMethod::Stop => {
                    self.fall_back(
                        WarningKind::OptionalStopsAsStops,
                        Reason::msg("post-reason-optional-stop-as-stop"),
                    );
                    ("stop", None, None)
                }
                OptionalStopMethod::Drop => {
                    self.fall_back(
                        WarningKind::OptionalStopsDropped,
                        Reason::msg("post-reason-optional-stop-dropped"),
                    );
                    return;
                }
            },
            MarkerKind::Comment(t) => ("comment", Some(t.clone()), None),
            MarkerKind::Dwell(d) => ("dwell", None, Some(*d)),
            MarkerKind::PassThrough(t) => ("pass_through", Some(t.clone()), None),
        };
        // The dwell may be for the spindle to come up to speed, and a typed
        // code may cut.
        if matches!(name, "dwell" | "pass_through") {
            self.restart_spindle();
        }
        self.cx
            .insert("marker.kind".into(), Value::Str(name.into()));
        self.event.clear();
        if let Some(c) = comment {
            self.event.insert("COMMENT", Val::Text(c));
        }
        if let Some(d) = dwell {
            let d = self.dwell_in_range(d);
            self.event.insert("DWELL", Val::Num(d));
            self.event.insert("DWELL_MS", Val::Num(d * 1000.0));
        }
        self.pass_through = name == "pass_through";
        self.block("manual_nc");
        self.pass_through = false;
        self.event.clear();
        self.cx.remove("marker.kind");
        // The operator may move the tool at a stop, and so may a typed code.
        if matches!(name, "stop" | "optional_stop" | "pass_through") {
            self.place = Standing::Unknown;
        }
        // Where the stop stops the spindle too, the program starts it again
        // before the next move, which may be a cut (#38).
        let spindle = &self.cp.post.spindle;
        if spindle.restart_after_stop
            && spindle.controlled
            && matches!(name, "stop" | "optional_stop")
            && self.spindle.is_some_and(|rpm| rpm > 0.0)
        {
            self.spindle_stopped = true;
        }
    }

    /// Writes `seg` as line moves within its own tolerance.
    fn linear(&mut self, tp: &ToolpathJob, seg: &Segment) -> Result<(), Refusal> {
        let tol = seg.motion().map_or(0.01, |m| f64::from(m.tol));
        for piece in linearize(seg, tol) {
            self.segment(tp, &piece)?;
        }
        Ok(())
    }

    /// An arc or helix: accepted, split and written as arc events, or
    /// linearized (spec 05 §5.5, D10 §4.2).
    fn arc(&mut self, tp: &ToolpathJob, seg: &Segment) -> Result<(), Refusal> {
        let (a, b, centre, normal, sweep, m, helix) = match seg {
            Segment::Arc {
                a,
                b,
                centre,
                normal,
                sweep,
                m,
            } => (a, b, *centre, *normal, *sweep, m, false),
            Segment::Helix {
                a,
                b,
                centre,
                normal,
                sweep,
                m,
            } => (a, b, *centre, *normal, *sweep, m, true),
            _ => unreachable!("arc() takes arcs and helices"),
        };
        let post = &self.cp.post;
        let cfg = &post.arcs;
        let feed = tp.feeds.get(m.feed);
        // The reasons' catalogue ids: tilted, off, plane.
        let (kind, tilted, off, in_plane) = if helix {
            (
                WarningKind::HelixesAsLines,
                "post-reason-helix-tilted",
                "post-reason-helixes-off",
                "post-reason-helixes-plane",
            )
        } else {
            (
                WarningKind::ArcsAsLines,
                "post-reason-arc-tilted",
                "post-reason-arcs-off",
                "post-reason-arcs-plane",
            )
        };
        let Some((plane, axis_positive)) = principal_plane(normal) else {
            self.fall_back(kind, Reason::msg(tilted));
            return self.linear(tp, seg);
        };
        let allowed = |planes: &[ArcPlane]| {
            planes.iter().any(|p| {
                *p == ArcPlane::Any
                    || matches!(
                        (p, plane),
                        (ArcPlane::XY, Plane::XY)
                            | (ArcPlane::XZ, Plane::XZ)
                            | (ArcPlane::YZ, Plane::YZ)
                    )
            })
        };
        // A rapid arc is always written as lines: no controller has one.
        if feed.is_none() {
            self.fall_back(kind, Reason::msg("post-reason-arc-rapid"));
            return self.linear(tp, seg);
        }
        let plane_name = match plane {
            Plane::XY => "XY",
            Plane::XZ => "XZ",
            Plane::YZ => "YZ",
        };
        let r = arcs::radius(a, centre, normal);
        let (enabled, planes) = if helix {
            (post.helix.enabled, &post.helix.planes)
        } else {
            (cfg.enabled, &cfg.planes)
        };
        let why = if !enabled {
            Some(Reason::msg(off))
        } else if !allowed(planes) {
            Some(Reason::with(in_plane, "plane", plane_name.to_owned()))
        } else if r < cfg.min_radius {
            Some(Reason::msg("post-reason-arc-radius-small"))
        } else if r > cfg.max_radius {
            Some(Reason::msg("post-reason-arc-radius-large"))
        } else {
            None
        };
        if let Some(why) = why {
            self.fall_back(kind, why);
            return self.linear(tp, seg);
        }
        let max = cfg.max_sweep_deg.of(cfg.centre_mode) * std::f64::consts::PI / 180.0;
        let mut n = ((sweep.abs() / max) - 1e-9).ceil().max(1.0) as usize;
        if cfg.centre_mode == CentreMode::R {
            n = self.r_pieces(plane, a, b, centre, normal, sweep, n, f64::from(m.tol))?;
        } else if self.centre_strays(plane, a, b, centre, normal, sweep, n) {
            n = n.max((sweep.abs() / std::f64::consts::PI - 1e-9).ceil() as usize);
        }
        let ccw = (sweep > 0.0) == axis_positive;
        // One move of the toolpath is counted once, however many pieces fail.
        let mut counted = false;
        for (pa, pb, sw) in split(a, b, centre, normal, sweep, n) {
            if let Err(why) = self.arc_piece(plane, ccw, helix, &pa, &pb, centre, sw, r, feed) {
                if !counted {
                    self.fall_back(kind, Reason::msg(why));
                    counted = true;
                }
                let piece = if helix {
                    Segment::Helix {
                        a: pa,
                        b: pb,
                        centre,
                        normal,
                        sweep: sw,
                        m: *m,
                    }
                } else {
                    Segment::Arc {
                        a: pa,
                        b: pb,
                        centre,
                        normal,
                        sweep: sw,
                        m: *m,
                    }
                };
                self.linear(tp, &piece)?;
            }
        }
        Ok(())
    }

    /// Into how many equal parts, `n` or more, an arc in the R form is split
    /// so that every part lies within `tol` as a controller solves it from
    /// the rounded ends and R (#85). Refused where parts of
    /// [`R_SMALLEST_SWEEP`] still do not.
    #[allow(clippy::too_many_arguments)]
    fn r_pieces(
        &self,
        plane: Plane,
        a: &AxisPos,
        b: &AxisPos,
        centre: fluut_geom::Point3,
        normal: fluut_geom::UnitVec3,
        sweep: f64,
        n: usize,
        tol: f64,
    ) -> Result<usize, Refusal> {
        const AXES: [&str; 3] = ["X", "Y", "Z"];
        let u = self.unit;
        let (iu, iv, _) = plane.axes();
        let d = self.decimals(AXES[iu]).max(self.decimals(AXES[iv]));
        // No finer than the coordinates: line moves are no better.
        let tol = (tol * u).max(libm::pow(10.0, -f64::from(d)));
        let default = WordFmt::default();
        let fmt = self.cp.post.words.get("R").unwrap_or(&default);
        let flat = |p: fluut_geom::Point3| {
            let c = arcs::coords(p);
            [c[iu] * u, c[iv] * u]
        };
        let round = |p: [f64; 2]| [round_dec(p[0], d), round_dec(p[1], d)];
        let c = flat(centre);
        let start = [(iu, 0), (iv, 1)].map(|(axis, k)| {
            self.emitted
                .get(AXES[axis])
                .copied()
                .unwrap_or_else(|| round(flat(a.xyz))[k])
        });
        let within = |n: usize| {
            let mut s = start;
            split(a, b, centre, normal, sweep, n)
                .iter()
                .all(|(_, pb, _)| {
                    let e = round(flat(pb.xyz));
                    let c = corrected_centre(s, e, c, 9);
                    let dist = |p: [f64; 2], q: [f64; 2]| libm::hypot(p[0] - q[0], p[1] - q[1]);
                    let (chord, r) = (dist(s, e), dist(c, s));
                    let written = round_dec(r * fmt.scale, fmt.decimals) / fmt.scale;
                    s = e;
                    // A part whose ends round to one point becomes a line.
                    chord == 0.0
                        || arcs::r_form_error(chord, r, written).is_some_and(|off| off <= tol)
                })
        };
        let most = (sweep.abs() / R_SMALLEST_SWEEP).ceil() as usize;
        (n..=most.max(n)).find(|&k| within(k)).ok_or(refuse(
            Capability::ArcForm,
            "an arc in the R form (arcs.centre_mode = \"r\") is further from the toolpath than \
             its tolerance, however it is split; give R more decimals (words.R.decimals), or \
             write arcs with I, J and K",
        ))
    }

    /// Whether rounding moves the centre written for a part of this arc that
    /// turns more than 180 degrees (#130). The centre is put on the bisector
    /// of the rounded ends (D10 §4.4): the closer those are, the further
    /// rounding turns the bisector, and a nearly closed circle moves by as
    /// much as the centre, millimetres in the worst case. Parts of at most
    /// 180 degrees keep their circle within the rounding.
    #[allow(clippy::too_many_arguments)]
    fn centre_strays(
        &self,
        plane: Plane,
        a: &AxisPos,
        b: &AxisPos,
        centre: fluut_geom::Point3,
        normal: fluut_geom::UnitVec3,
        sweep: f64,
        n: usize,
    ) -> bool {
        const AXES: [&str; 3] = ["X", "Y", "Z"];
        if (sweep / n as f64).abs() <= std::f64::consts::PI + 1e-9
            || (sweep / n as f64).abs() >= 2.0 * std::f64::consts::PI - 1e-9
        {
            return false;
        }
        let u = self.unit;
        let (iu, iv, _) = plane.axes();
        let d = self.decimals(AXES[iu]).max(self.decimals(AXES[iv]));
        let limit = 2.0 * libm::pow(10.0, -f64::from(d));
        let flat = |p: fluut_geom::Point3| {
            let c = arcs::coords(p);
            [c[iu] * u, c[iv] * u]
        };
        let round = |p: [f64; 2]| [round_dec(p[0], d), round_dec(p[1], d)];
        let c = flat(centre);
        let mut s = [(iu, 0), (iv, 1)].map(|(axis, k)| {
            self.emitted
                .get(AXES[axis])
                .copied()
                .unwrap_or_else(|| round(flat(a.xyz))[k])
        });
        split(a, b, centre, normal, sweep, n)
            .iter()
            .any(|(_, pb, _)| {
                let e = round(flat(pb.xyz));
                let c2 = corrected_centre(s, e, c, d);
                let strays = e == s || libm::hypot(c2[0] - c[0], c2[1] - c[1]) > limit;
                s = e;
                strays
            })
    }

    fn decimals(&self, key: &str) -> u32 {
        self.cp.post.words.get(key).map_or(3, |w| w.decimals)
    }

    /// Writes one arc piece with centre correction (D10 §4.4). Fails with
    /// the reason's catalogue id if the rounded arc fails the radius check even with 6
    /// decimals, or its rounded chord vanishes; the caller then linearizes
    /// it.
    #[allow(clippy::too_many_arguments)]
    fn arc_piece(
        &mut self,
        plane: Plane,
        ccw: bool,
        helix: bool,
        a: &AxisPos,
        b: &AxisPos,
        centre: fluut_geom::Point3,
        sweep: f64,
        radius: f64,
        feed: Option<f64>,
    ) -> Result<(), &'static str> {
        const AXES: [&str; 3] = ["X", "Y", "Z"];
        const INC: [&str; 3] = ["I", "J", "K"];
        const ABS: [&str; 3] = ["IA", "JA", "KA"];
        let u = self.unit;
        let (iu, iv, _) = plane.axes();
        let out = |p: fluut_geom::Point3| arcs::coords(p).map(|v| v * u);
        let (s, e, c) = (out(a.xyz), out(b.xyz), out(centre));
        let d0 = self.decimals(AXES[iu]).max(self.decimals(AXES[iv]));
        let start = |k: usize| {
            self.emitted
                .get(AXES[k])
                .copied()
                .unwrap_or_else(|| round_dec(s[k], d0))
        };
        let s2 = [start(iu), start(iv)];
        let full = sweep.abs() >= 2.0 * std::f64::consts::PI - 1e-9;
        let form = self.cp.post.arcs.centre_mode;
        let tol = self.cp.post.arcs.radius_tolerance * u;
        let mut chosen = None;
        for d in d0..=d0.max(6) {
            let e2 = [round_dec(e[iu], d), round_dec(e[iv], d)];
            if !full && e2 == s2 {
                return Err("post-reason-arc-too-short");
            }
            let mut c2 = corrected_centre(s2, e2, [c[iu], c[iv]], d);
            // The start can have more decimals than this arc, after one that
            // needed them: check the centre that I, J and K write (#39).
            if form == CentreMode::IjkIncremental {
                for (k, idx) in [iu, iv].into_iter().enumerate() {
                    let di = if d > d0 { d } else { self.decimals(INC[idx]) };
                    c2[k] = s2[k] + round_dec(c2[k] - s2[k], di);
                }
            }
            // An arc in the R form gives no centre to check: `r_pieces` did.
            if form == CentreMode::R || radius_error(s2, e2, c2) <= tol {
                chosen = Some((d, e2, c2));
                break;
            }
        }
        let Some((d, e2, c2)) = chosen else {
            return Err("post-reason-arc-radius-check");
        };
        let mut extra = Vec::new();
        // I, J and K, or R, in the post's centre form; the words of another
        // form have no value, so a block that lists them all writes one form.
        for (k, idx) in [(0, iu), (1, iv)] {
            match form {
                CentreMode::IjkIncremental => {
                    extra.push((INC[idx], Val::Num(c2[k] - s2[k])));
                }
                CentreMode::IjkAbsolute => extra.push((INC[idx], Val::Num(c2[k]))),
                CentreMode::R => {}
            }
            extra.push((ABS[idx], Val::Num(c2[k])));
        }
        let c1 = corrected_centre(s2, e2, [c[iu], c[iv]], 9);
        let r_out = libm::hypot(c1[0] - s2[0], c1[1] - s2[1]);
        if form == CentreMode::R {
            // Never negative: a part turns at most 180 degrees.
            extra.push(("R", Val::Num(r_out)));
        }
        extra.push(("Radius", Val::Num(radius * u)));
        extra.push(("PLANE", Val::Text(plane.code().into())));
        if d > d0 {
            for k in [iu, iv] {
                self.dec_override.insert(AXES[k], d);
                self.dec_override.insert(INC[k], d);
                self.dec_override.insert(ABS[k], d);
            }
        }
        // RS-274 and Grbl reject an arc without an in-plane axis word, even
        // a full circle, so those words are always written.
        self.last_word.remove(AXES[iu]);
        self.last_word.remove(AXES[iv]);
        let event = match (helix, ccw) {
            (false, true) => "arc_ccw",
            (false, false) => "arc_cw",
            (true, true) => "helix_ccw",
            (true, false) => "helix_cw",
        };
        self.motion(event, b, feed, extra);
        self.dec_override.clear();
        Ok(())
    }

    /// Whether the post has block `block` with at least one line. A block
    /// emptied by `mode = "remove"` counts as absent, so its event falls back
    /// (e.g. `plunge` to `feed`) instead of writing nothing.
    fn has(&self, block: &str) -> bool {
        self.cp.blocks.get(block).is_some_and(|l| !l.is_empty())
    }

    /// Event for a line move (D10 §4.2).
    fn classify_line(
        &self,
        a: &AxisPos,
        b: &AxisPos,
        motion: Motion,
        feed: FeedRef,
    ) -> &'static str {
        if motion == Motion::Rapid || feed == FeedRef::Rapid {
            return "rapid";
        }
        let down = b.xyz.z() < a.xyz.z();
        match motion {
            Motion::Retract if self.has("retract") => "retract",
            Motion::Plunge | Motion::Ramp if down && self.has("plunge") => "plunge",
            _ => "feed",
        }
    }

    fn motion(
        &mut self,
        event: &'static str,
        b: &AxisPos,
        feed: Option<f64>,
        extra: Vec<(&'static str, Val)>,
    ) {
        let u = self.unit;
        self.event.clear();
        self.event.extend(extra);
        self.event.insert("X", Val::Num(b.xyz.x() * u));
        self.event.insert("Y", Val::Num(b.xyz.y() * u));
        self.event.insert("Z", Val::Num(b.xyz.z() * u));
        if let Some(a) = b.a {
            let letter = self.job.machine.rotary.letter.as_str();
            let mut w = self.a_word(a) + self.wind;
            if event == "rapid" {
                w = self.nearest_a(w);
            }
            self.a_at = Some(w);
            self.event.insert(letter, Val::Num(w));
        }
        let mut feed_changed = false;
        if let Some(f) = feed {
            let written = self.feed_in_range(f);
            self.event.insert("F", Val::Num(written * u));
            if self.feed != Some(f) {
                feed_changed = true;
                self.feed = Some(f);
                self.update_state_cx();
                if self.has("feed_change") {
                    self.render("feed_change", true);
                }
            }
        }
        self.cx
            .insert("state.moved".into(), Value::Bool(self.moved));
        // `first_*` starts a run of one motion type, and starts it again
        // when the feed changes: a post that writes F only there (Vectric
        // style) then never runs on at a stale feed.
        let first = format!("first_{event}");
        let starts_run = self.prev_event.as_deref() != Some(event) || feed_changed;
        let name = if starts_run && self.has(&first) {
            first
        } else {
            event.to_owned()
        };
        self.render(&name, true);
        self.prev_event = Some(event.to_owned());
        self.event.clear();
        self.last_pos = Some(*b);
    }

    /// Fires a non-motion block, then applies the safety rule.
    fn block(&mut self, name: &str) {
        if self.render(name, false) > 0 {
            self.after_block();
        }
    }

    /// The safety rule (see module docs): the next move writes every axis.
    fn after_block(&mut self) {
        for w in POSITION_WORDS {
            self.last_word.remove(w);
            self.emitted.remove(w);
        }
        self.motion_code = None;
        self.prev_event = None;
        self.last_pos = None;
    }

    fn value(&self, key: &str) -> Option<&Val> {
        self.event.get(key).or_else(|| self.base.get(key))
    }

    /// Renders block `name`; returns the number of lines written.
    fn render(&mut self, name: &str, is_motion: bool) -> usize {
        let Some(lines) = self.cp.blocks.get(name) else {
            return 0;
        };
        let post = &self.cp.post;
        let dc = post.output.decimal_char.as_str();
        let default_fmt = WordFmt {
            decimals: post.output.units.decimals(),
            ..WordFmt::default()
        };
        let mut written = 0;
        for l in lines {
            if let Some(w) = &l.when
                && w.eval(&self.cx as &dyn Context) != Value::Bool(true)
            {
                continue;
            }
            // `[N]` is the line number; it does not count as a word below.
            let numbered_here = l
                .toks
                .iter()
                .any(|t| matches!(t, Tok::Word(k) | Tok::Placeholder(k) if k == "N"));
            if numbered_here {
                self.event.insert("N", Val::Num(self.line_no as f64));
            }
            let mut text = String::new();
            let mut lit = String::new();
            let mut words = 0;
            let mut shown = 0;
            let mut options = 0;
            let mut changed: Vec<(String, String, Option<f64>)> = Vec::new();
            for t in &l.toks {
                match t {
                    Tok::Lit(s) => {
                        text.push_str(s);
                        lit.push_str(s);
                    }
                    Tok::Word(key) => {
                        let counts = key != "N";
                        words += usize::from(counts);
                        let over = self.dec_override.get(key.as_str()).map(|&d| WordFmt {
                            decimals: d,
                            ..post.words[key].clone()
                        });
                        let f = over.as_ref().unwrap_or(&post.words[key]);
                        let Some(v) = self.value(key).cloned() else {
                            strip_attached(&mut text);
                            strip_attached(&mut lit);
                            continue;
                        };
                        let s = match &v {
                            Val::Num(n) => format!("{}{}", f.prefix, format_number(*n, f, dc)),
                            Val::Text(s) => {
                                let at = format!("{text}{}", f.prefix);
                                format!("{}{}", f.prefix, self.text_value(key, s, &at))
                            }
                        };
                        if f.when == When::Changed && self.last_word.get(key) == Some(&s) {
                            strip_attached(&mut text);
                            strip_attached(&mut lit);
                            continue;
                        }
                        shown += usize::from(counts);
                        let rounded = match &v {
                            Val::Num(n) => Some(round_dec(n * f.scale, f.decimals) / f.scale),
                            Val::Text(_) => None,
                        };
                        changed.push((key.clone(), s.clone(), rounded));
                        text.push_str(&s);
                    }
                    // An option in mm or mm/min is a length or a feed, in the
                    // program's unit (#39); others are written as given.
                    Tok::Option(name) => match self.cp.options.get(name) {
                        Some(OptionValue::Num(n)) => {
                            options += 1;
                            strip_attached(&mut lit);
                            let u = match post.options.get(name).map(|o| o.unit.as_str()) {
                                Some("mm" | "mm/min") => self.unit,
                                _ => 1.0,
                            };
                            text.push_str(&format_number(n * u, &default_fmt, dc));
                        }
                        Some(OptionValue::Text(s)) => {
                            options += 1;
                            strip_attached(&mut lit);
                            text.push_str(s);
                        }
                        Some(OptionValue::Bool(_)) | None => {}
                    },
                    Tok::Placeholder(p) => {
                        let counts = p != "N";
                        match self.value(p).cloned() {
                            Some(Val::Num(n)) => {
                                shown += usize::from(counts);
                                let mut f = default_fmt.clone();
                                if let Some(&d) = self.dec_override.get(p.as_str()) {
                                    f.decimals = d;
                                }
                                text.push_str(&format_number(n, &f, dc));
                            }
                            Some(Val::Text(s)) => {
                                shown += 1;
                                let v = self.text_value(p, &s, &text);
                                text.push_str(&v);
                            }
                            // The index angle of an axis the machine does
                            // not have: its letter goes too (#88).
                            None if p.starts_with("INDEX_") => strip_attached(&mut text),
                            None => {}
                        }
                    }
                }
            }
            // D10 §3.1: drop a line whose words are all suppressed and whose
            // literal text is at most the motion code already in effect. An
            // option keeps a line, except the feed of a rapid that moves
            // nothing (#39).
            let lit_code = motion_code(&lit);
            let lit_trim = lit.trim();
            if words > 0
                && shown == 0
                && ((lit_trim.is_empty() && options == 0)
                    || (lit_code.is_some()
                        && lit_code == self.motion_code
                        && lit_trim.split_whitespace().count() == 1))
            {
                continue;
            }
            let mut text = text.trim().to_owned();
            if text.is_empty() {
                continue;
            }
            for (k, s, rounded) in changed {
                if let Some(r) = rounded
                    && POSITION_WORDS.contains(&k.as_str())
                {
                    self.emitted.insert(k.clone(), r);
                }
                self.last_word.insert(k, s);
            }
            if lit_code.is_some() {
                self.motion_code = lit_code;
            }
            for (from, to) in &post.output.substitute {
                text = text.replace(from.as_str(), to);
            }
            self.push_line(text, is_motion, !numbered_here);
            if numbered_here {
                self.next_line_number();
            }
            written += 1;
        }
        self.event.remove("N");
        written
    }

    /// `s` with `output.substitute_values` applied when `name` is user text
    /// (not to a manual NC item's text passed through as code).
    fn user_text(&self, name: &str, s: &str) -> String {
        let mut s = s.to_owned();
        if USER_TEXT.contains(&name) && !self.pass_through {
            for (from, to) in &self.cp.post.output.substitute_values {
                s = s.replace(from.as_str(), to);
            }
        }
        s
    }

    /// The text value `s` of placeholder `name`, written after `before` in
    /// its line: user text gets the post's replacements, then is made safe
    /// for its place (#84); other text is written as it is.
    fn text_value(&mut self, name: &str, s: &str, before: &str) -> String {
        if !USER_TEXT.contains(&name) {
            return s.to_owned();
        }
        let s = self.user_text(name, s);
        let ctx = text::context_after(before, self.cp.post.comments.nesting);
        self.safe_text(&s, ctx)
    }

    fn next_line_number(&mut self) {
        let ln = &self.cp.post.line_numbering;
        self.line_no += ln.increment;
        if self.line_no > ln.maximum {
            self.line_no = ln.start;
            let max = ln.maximum.to_string();
            self.fall_back(
                WarningKind::LineNumbersRestarted,
                Reason::with("post-reason-line-number-max", "max", max),
            );
        }
    }

    /// Appends a line: within the longest line (comments shortened or left
    /// out, #84), line number (if enabled and `numbered`), line map entry
    /// (if `is_motion`), byte count. A line of comments alone that cannot
    /// fit is not written.
    fn push_line(&mut self, text: String, is_motion: bool, numbered: bool) {
        let post = &self.cp.post;
        let ln = &post.line_numbering;
        let number = numbered && ln.enabled && !text.starts_with(['%', ':']);
        let prefix = if number {
            format!("{}{} ", ln.prefix, self.line_no)
        } else {
            String::new()
        };
        let max = post.output.max_line_length;
        let room = if max == 0 {
            0
        } else {
            max.saturating_sub(prefix.chars().count()).max(1)
        };
        let fit = text::fit(&text, room, &post.comments);
        let reason = || Reason::with("post-reason-line-length", "max", max.to_string());
        for _ in 0..fit.shortened {
            self.fall_back(WarningKind::CommentsShortened, reason());
        }
        for _ in 0..fit.dropped {
            self.fall_back(WarningKind::CommentsDropped, reason());
        }
        let Some(text) = fit.text else {
            return;
        };
        self.moved |= is_motion;
        let text = if number {
            self.next_line_number();
            format!("{prefix}{text}")
        } else {
            text
        };
        if is_motion && let Some((setup, toolpath, pass, segment)) = self.at {
            self.line_map.push(LineMapEntry {
                file: self.files.len(),
                line: self.lines.len(),
                setup,
                toolpath,
                pass,
                segment,
            });
        }
        self.bytes += (text.len() + self.eol.len()) as u64;
        let mut fault = self.checker.line(&text).err();
        if let Some(code) = machine_move(&text) {
            if self.job.machine.homed {
                self.homed = true;
                self.fall_back(
                    WarningKind::MachineCoordinates,
                    Reason::msg("post-reason-machine-coordinates"),
                );
            } else if fault.is_none() {
                fault = Some(Fault {
                    why: format!(
                        "{code} moves in machine coordinates, and the machine is not homed: \
                         turn on Homed in the Machines window if you home it before each \
                         program, or take the code out"
                    ),
                    code,
                });
            }
        }
        if let Some(f) = fault {
            let setup = self.in_setup.and_then(|s| self.job.setups.get(s));
            let toolpath = self
                .in_toolpath
                .and_then(|(s, t)| self.job.setups.get(s)?.toolpaths.get(t));
            self.rejected.add(
                f.why,
                DialectLine {
                    setup: setup.map(|s| s.name.clone()),
                    toolpath: toolpath.map(|t| t.name.clone()),
                    file: self.files.len(),
                    line: self.lines.len() + 1,
                    text: text.clone(),
                },
            );
        }
        self.lines.push(text);
    }
}

/// The most decimals [`Emitter::keep_digits`] gives an F: enough for every
/// number above 0, so that F is never written as 0.
const MAX_FEED_DECIMALS: u32 = 330;

/// With `feed.rotary_method = "linear_only"`, how many times faster than
/// the toolpath means a cut may run before it is warned about, and before
/// the toolpath is refused (#116).
const FASTER: f64 = 1.01;
const TOO_FAST: f64 = 2.0;
/// A rotary line is written to turn the axis at most this much of its
/// highest speed: the feed words are rounded, and the margin keeps the
/// rounding from taking a line over the limit (#118).
const SPEED_MARGIN: f64 = 0.998;

/// A line that turns the rotary axis, as it is written.
struct Turn {
    /// The way of the tool tip on the part, mm.
    tip: f64,
    /// The way along X, Y and Z, mm.
    linear: f64,
    /// The turn, degrees.
    angle: f64,
}

impl Turn {
    /// How long the line takes at `feed` mm/min on the part; `None` for a
    /// line that moves nothing. A tip on the axis has no way to go, and
    /// turns as many degrees per minute as its feed has mm.
    fn minutes(&self, feed: f64) -> Option<f64> {
        let way = if self.tip > 0.0 { self.tip } else { self.angle };
        (way > 0.0).then(|| way / feed)
    }
}

/// The feed `m` cuts at, mm/min; `None` for a rapid.
fn cutting_feed(tp: &ToolpathJob, m: &MotionInfo) -> Option<f64> {
    if m.motion == Motion::Rapid {
        return None;
    }
    tp.feeds.get(m.feed)
}

/// A speed of the rotary axis for a message.
fn rpm_text(v: f64) -> String {
    let decimals = if v >= 100.0 { 0 } else { 2 };
    let f = WordFmt {
        decimals,
        ..WordFmt::default()
    };
    format_number(v, &f, ".")
}

/// `seg` turns the rotary axis at a feed: the axis cannot be clamped for it.
fn turns_while_cutting(seg: &Segment) -> bool {
    let (Some(a), Some(b), Some(m)) = (seg.start(), seg.end(), seg.motion()) else {
        return false;
    };
    let rapid = m.motion == Motion::Rapid || m.feed == FeedRef::Rapid;
    !rapid && (a.a != b.a || a.b != b.b)
}

/// How many runs of one tool the program has: the files of one file per
/// tool. Toolpaths of markers only change no tool.
fn tool_runs(job: &PostJob) -> usize {
    let mut runs = 0;
    let mut tool = None;
    for t in job.setups.iter().flat_map(|s| &s.toolpaths) {
        if moves(t) && tool != Some(t.tool.number) {
            runs += 1;
            tool = Some(t.tool.number);
        }
    }
    runs
}

fn lerp(a: &AxisPos, b: &AxisPos, f: f64) -> AxisPos {
    let mix = |x: Option<f64>, y: Option<f64>| match (x, y) {
        (Some(x), Some(y)) => Some(x + (y - x) * f),
        _ => y,
    };
    AxisPos {
        xyz: a.xyz.lerp(b.xyz, f),
        a: mix(a.a, b.a),
        b: mix(a.b, b.b),
    }
}

/// The turn an indexed Setup needs from the part as mounted, in degrees;
/// `None` when the index angle is a whole number of turns (#100).
fn index_turn(s: &SetupJob) -> Option<f64> {
    let v = s.index_a?;
    let r = v.rem_euclid(360.0);
    (r > 1e-9 && r < 360.0 - 1e-9).then_some(v)
}

/// `p` and `q` are over the same point of the part.
fn same_xy(p: &AxisPos, q: &AxisPos) -> bool {
    let (dx, dy) = (p.xyz.x() - q.xyz.x(), p.xyz.y() - q.xyz.y());
    (dx * dx + dy * dy).sqrt() <= SAME
}

/// `p` is over `q`, at height `z`.
fn same_place(p: &AxisPos, q: &AxisPos, z: f64) -> bool {
    same_xy(p, q) && (p.xyz.z() - z).abs() <= SAME
}

/// Whether `links` are the moves a canned cycle makes from hole `from` to
/// hole `to`, with the rotary axes still: from the R plane `r` straight up
/// to `level`, the height it returns to, straight across, and straight down
/// (#99, #86). In G99 `level` is the R plane, so every point lies on one
/// line.
fn makes_links(from: &AxisPos, to: &AxisPos, r: f64, level: f64, links: &[AxisPos]) -> bool {
    let (fx, fy) = (from.xyz.x(), from.xyz.y());
    let (dx, dy) = (to.xyz.x() - fx, to.xyz.y() - fy);
    let len2 = dx * dx + dy * dy;
    let still = |p: &AxisPos| p.a == to.a && p.b == to.b;
    let mut last = at_z(from, r);
    still(from)
        && links.iter().all(|p| {
            let (px, py) = (p.xyz.x() - fx, p.xyz.y() - fy);
            let along = if len2 > 0.0 {
                ((px * dx + py * dy) / len2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let (ex, ey) = (px - along * dx, py - along * dy);
            let (z, pz) = (last.xyz.z(), p.xyz.z());
            let path = if same_place(p, &last, z) {
                true
            } else if same_xy(p, &last) {
                // Up over the first hole, or down over the second.
                let way = same_xy(p, from) && pz > z || same_xy(p, to) && pz < z;
                way && pz >= r - SAME && pz <= level + SAME
            } else {
                (z - level).abs() <= SAME && (pz - level).abs() <= SAME
            };
            last = *p;
            path && (ex * ex + ey * ey).sqrt() <= SAME && still(p)
        })
}

/// `v` as format `fmt` with `decimals` writes it, in its own unit.
fn as_written(v: f64, fmt: &WordFmt, decimals: u32) -> f64 {
    round_dec(v * fmt.scale, decimals) / fmt.scale
}

/// How far the drill backs off between pecks, mm: the toolpath's own for a
/// chip break, and at most half the peck.
fn peck_gap(tp: &ToolpathJob, c: &CycleParams) -> f64 {
    let gap = match (c.kind, tp.chip_break_retract) {
        (CycleKind::ChipBreak, Some(g)) if g > 0.0 => g,
        _ => PECK_GAP,
    };
    c.peck.map_or(gap, |q| gap.min(q / 2.0))
}

/// The conditions of a cycle block, for a cycle that is not written yet.
struct CycleContext<'a> {
    cx: &'a BTreeMap<String, Value>,
    c: &'a CycleParams,
}

impl Context for CycleContext<'_> {
    fn get(&self, path: &str) -> Option<Value> {
        match path {
            "cycle.kind" | "cycle.dwell" => Some(cycle_value(self.c, path)),
            _ => Context::get(self.cx, path),
        }
    }
}

/// `cycle.kind`, or `cycle.dwell` (seconds, 0 for none), of `c`.
fn cycle_value(c: &CycleParams, path: &str) -> Value {
    if path == "cycle.kind" {
        Value::Str(cycle_name(c.kind).as_str().into())
    } else {
        Value::Num(c.dwell_s.unwrap_or(0.0))
    }
}

fn at_z(p: &AxisPos, z: f64) -> AxisPos {
    AxisPos {
        xyz: Point3::new(p.xyz.x(), p.xyz.y(), z),
        ..*p
    }
}

fn cycle_name(k: CycleKind) -> CycleName {
    match k {
        CycleKind::Drill => CycleName::Drill,
        CycleKind::Spot => CycleName::Spot,
        CycleKind::Peck => CycleName::Peck,
        CycleKind::ChipBreak => CycleName::ChipBreak,
        CycleKind::Tap => CycleName::Tap,
        CycleKind::Ream => CycleName::Ream,
        CycleKind::Bore => CycleName::Bore,
    }
}

/// Removes the letters written directly before a suppressed word (`F` in
/// `F[F]`) and one space before them, so `G1 X[X] Y[Y]` without `X` reads
/// `G1 Y…`.
fn strip_attached(s: &mut String) {
    while s.ends_with(|c: char| c.is_ascii_alphabetic()) {
        s.pop();
    }
    if s.ends_with(' ') {
        s.pop();
    }
}

/// The motion code a line's literal text starts with, normalised (`G00` →
/// `G0`), if any.
fn motion_code(lit: &str) -> Option<String> {
    let first = lit.split_whitespace().next()?;
    let n = first.strip_prefix(['G', 'g'])?;
    match n.trim_start_matches('0') {
        "" => Some("G0".into()),
        d @ ("1" | "2" | "3") => Some(format!("G{d}")),
        _ => None,
    }
}

/// The whole turns to take off a turn of `delta` degrees to make it the
/// short way round. A turn of up to a half turn (a tie included) is kept as
/// written, so that plain index turns do not change (#120).
fn whole_turns(delta: f64) -> f64 {
    if delta.abs() <= 180.0 + 1e-9 {
        0.0
    } else {
        (delta / 360.0).round()
    }
}
