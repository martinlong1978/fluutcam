// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a program of several toolpaths and Setups needs before it can be
//! posted. Each finding stops the post; the window and a calculation show it
//! before that as a warning, since the toolpaths themselves are good.
//!
//! **Tool numbers (#167).** The post changes the tool where the number
//! changes, so two different tools with one number would share one.
//!
//! **A tool without a number (#196).** `T0` is an empty spindle on some
//! controllers, and `H0` is no tool length.
//!
//! **The part held another way (#168).** Without a stop the program would go
//! on to the next Setup with the part as it lies.
//!
//! **One work offset, two work zeros (#194).** The controller has one zero for
//! each work offset. Without a stop to set it again, the second Setup would
//! run with the zero of the first.
//!
//! **Two Sheets, one work offset (#232).** They are two pieces of material.
//! Without a stop to change it, the second would be cut into the first.
//!
//! Besides those, what the user should know before the program runs (#174):
//! which Setups have no good simulation ([`Session::simulation_checks`]), and
//! which warnings mean that the machine may hit something ([`machine_risks`]).

use super::table::is_stop;
use super::{JobReport, Session};
use crate::frame::{Mount, SetupFrame};
use crate::graph::NodeId;
use crate::sim::{SimResult, SimSettings};
use fluut_geom::Point3;
use fluut_model::params::ToolpathTypeId;
use fluut_model::project::{Project, Setup, SetupKind, StockSpec, Toolpath};
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_model::tools::Tool;
use fluut_model::{Diagnostic, Severity};
use std::collections::{BTreeMap, BTreeSet};

const NUMBER: &str = "cam.tool.number_shared";
const NO_NUMBER: &str = "cam.tool.number_missing";
const TURNED: &str = "setup.part.turned";
const ZERO: &str = "setup.zero.shared_offset";
const SHEET: &str = "setup.sheet.change";

/// The codes of these checks. They read the whole project as it is now, so
/// one kept with a result may be out of date: ask
/// [`Session::program_warnings`].
pub const PROGRAM_CHECKS: [&str; 5] = [NUMBER, NO_NUMBER, TURNED, ZERO, SHEET];

/// The codes of the warnings that mean a possible collision, a cut into what
/// should stay, or an end of the travel; one that ends with a dot stands for
/// all that begin with it. `param.heights.below_stock` is not one: almost
/// every through cut has it, and a window that always opens is not read.
const RISKS: [&str; 8] = [
    "cam.fixture.cut",
    "cam.geometry.drawing_incomplete",
    "cam.geometry.face_unchecked",
    "cam.model.cut_into",
    "cam.trace.below_stock",
    "model.geometry.mesh.open",
    "setup.fixtures.",
    "setup.travel.",
];

/// Whether a warning with this code means that the machine may hit something.
pub fn is_machine_risk(code: &str) -> bool {
    RISKS
        .iter()
        .any(|r| code == *r || (r.ends_with('.') && code.starts_with(r)))
}

/// The warnings of `reports` that mean that the machine may hit something.
pub fn machine_risks(reports: &[JobReport]) -> Vec<Diagnostic> {
    let all = reports.iter().flat_map(|r| {
        let on = |d: &Diagnostic| d.clone().on(&r.toolpath);
        r.diagnostics.iter().map(on)
    });
    let mut out: Vec<Diagnostic> = Vec::new();
    for d in all.filter(|d| d.severity == Severity::Warning && is_machine_risk(&d.code)) {
        if !out.contains(&d) {
            out.push(d);
        }
    }
    out
}

/// What the simulation says of a Setup as it is now.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SimState {
    Never,
    /// Something it depends on has changed since.
    OutOfDate,
    Done {
        errors: usize,
        warnings: usize,
    },
}

/// A Setup of the program and its simulation.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SetupCheck {
    pub setup: String,
    pub name: String,
    pub state: SimState,
}

/// A finding about a program.
pub(super) struct ProgramNote {
    code: &'static str,
    /// The toolpaths it shows on; the last one is where it goes wrong.
    toolpaths: Vec<String>,
    message: String,
}

impl ProgramNote {
    /// As the error that stops the post.
    pub fn error(&self) -> Diagnostic {
        let d = Diagnostic::error(self.code, format!("cannot post: {}", self.message));
        match self.toolpaths.last() {
            Some(t) => d.on(t),
            None => d,
        }
    }

    fn warnings(&self) -> impl Iterator<Item = Diagnostic> + '_ {
        let d = |t: &String| Diagnostic::warning(self.code, self.message.clone()).on(t);
        self.toolpaths.iter().map(d)
    }
}

/// The last Setup that cuts in a work offset.
struct ZeroUse<'a> {
    setup: &'a Setup,
    resolved: &'a ResolvedSetup,
    /// A stop has come since its last cut.
    stopped: bool,
}

/// How far apart two work zeros may be and still count as one, mm: a picked
/// point of a model file holds rounding errors.
const ONE_ZERO: f64 = 0.01;

/// A toolpath that may move a tool: it is enabled, and of a type that cuts.
/// Whether it does is in its result ([`Session::in_program`]).
fn may_move(t: &Toolpath) -> bool {
    t.is_enabled() && t.kind() != ToolpathTypeId::ManualNc
}

/// The toolpath whose tool is in the spindle when Setup `si` of `project`
/// starts, with the index of its Setup: the last one before it that the
/// program moves. A Setup that cuts nothing leaves the tool of the one before.
pub(super) fn last_before<'a>(
    project: &'a Project,
    si: usize,
    in_program: &dyn Fn(&Toolpath) -> bool,
) -> Option<(usize, &'a Toolpath)> {
    let setups = project.setups[..si].iter().enumerate().rev();
    setups
        .flat_map(|(i, s)| s.toolpaths.iter().rev().map(move |t| (i, t)))
        .find(|(_, t)| in_program(t))
}

/// Whether two definitions are one tool: the same but for the cutting data.
/// So a tool of a library copied under another id is the same tool.
fn same_tool(a: &Tool, b: &Tool) -> bool {
    let bare = |t: &Tool| Tool {
        presets: Vec::new(),
        ..t.clone()
    };
    std::ptr::eq(a, b) || bare(a) == bare(b)
}

fn tool_name(t: &Tool) -> &str {
    if t.name.is_empty() { &t.id } else { &t.name }
}

impl Session {
    /// Which toolpaths move a tool in a program, as the post takes them: one
    /// with nothing left to cut is not in it, nor is its tool (#224). One that
    /// is not calculated yet counts, since nothing says that it cuts nothing.
    pub(super) fn in_program(&self) -> impl Fn(&Toolpath) -> bool + '_ {
        let graph = self.graph();
        move |t| {
            may_move(t) && {
                let hash = graph.hash(&NodeId::Result(t.id.clone()));
                let result = hash.and_then(|h| self.result_for(h));
                result.is_none_or(|r| fluut_post::moves_tool(&r))
            }
        }
    }

    /// The Setups that move the tool, in the order of the program, each with
    /// the state of its simulation.
    pub fn simulation_checks(&self, settings: &SimSettings) -> Vec<SetupCheck> {
        let divided = self.divided();
        let setups = divided.project().setups.iter();
        setups
            .filter(|s| s.toolpaths.iter().any(may_move))
            .map(|s| {
                let of = |severity| {
                    move |r: &SimResult| {
                        let all = r.diagnostics.iter();
                        all.filter(|d| d.severity == severity).count()
                    }
                };
                let state = match self.simulation(&s.id, settings) {
                    Some(r) => SimState::Done {
                        errors: of(Severity::Error)(&r),
                        warnings: of(Severity::Warning)(&r),
                    },
                    None if self.sims.contains_key(&s.id) => SimState::OutOfDate,
                    None => SimState::Never,
                };
                SetupCheck {
                    setup: s.id.clone(),
                    name: if s.name.is_empty() { &s.id } else { &s.name }.clone(),
                    state,
                }
            })
            .collect()
    }

    /// What stops a program of the Setups that `chosen` accepts.
    pub(super) fn program_notes(&self, chosen: &dyn Fn(&str) -> bool) -> Vec<ProgramNote> {
        let divided = self.divided();
        let setups: Vec<&Setup> = divided
            .project()
            .setups
            .iter()
            .map(|s| &**s)
            .filter(|s| chosen(&s.id))
            .collect();
        let moves = self.in_program();
        let mut notes = self.missing_numbers(&setups, &moves);
        notes.extend(self.shared_numbers(&setups, &moves));
        notes.extend(self.turned_parts(&setups, &moves));
        let sheets = self.new_sheets(&setups, &moves);
        let mut zeros = self.new_zeros(&setups, &moves).0;
        // Of two Sheets, the change of the material says more (#232).
        zeros.retain(|z| !sheets.iter().any(|s| s.toolpaths == z.toolpaths));
        notes.extend(zeros);
        notes.extend(sheets);
        notes
    }

    /// The findings that would stop a program of every Setup, as warnings on
    /// their toolpaths. Quick: it calculates nothing, and takes the results
    /// that are there.
    pub fn program_warnings(&self) -> Vec<Diagnostic> {
        let notes = self.program_notes(&|_| true);
        notes.iter().flat_map(ProgramNote::warnings).collect()
    }

    pub(super) fn add_program_warnings(&self, reports: &mut [JobReport]) {
        for d in self.program_warnings() {
            let rep = reports
                .iter_mut()
                .find(|r| Some(&r.toolpath) == d.toolpath.as_ref());
            if let Some(rep) = rep {
                rep.diagnostics.push(d);
            }
        }
    }

    /// The part as a Setup needs it held; `None` for a Setup with an error,
    /// which does not get as far as a program.
    fn mount(&self, r: Option<&ResolvedSetup>) -> Option<Mount> {
        let r = r?;
        Mount::new(r, &self.setup_bodies(r).ok()?).ok()
    }

    /// Each Setup that needs the part held another way than the one before
    /// it, with no stop between their moves (#168). An optional stop does
    /// not count: the controller may be set to pass it. Nor does another
    /// work offset, since FluutCAM cannot see whether a second part lies
    /// ready there.
    fn turned_parts(
        &self,
        setups: &[&Setup],
        moves: &dyn Fn(&Toolpath) -> bool,
    ) -> Vec<ProgramNote> {
        let resolved = resolve_all(&self.project);
        let mount = |id: &str| {
            let r = resolved.iter().flatten().find(|r| r.id == id);
            self.mount(r)
        };
        let mut out = Vec::new();
        let mut before: Option<(&Setup, Option<Mount>)> = None;
        let mut stopped = false;
        for s in setups {
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                if !moves(t) {
                    stopped |= is_stop(t);
                    continue;
                }
                if before.is_none_or(|(b, _)| b.id != s.id) {
                    let m = mount(&s.id);
                    if let Some((b, Some(from))) = before
                        && let Some(to) = m
                        && !stopped
                        && !from.stays_for(&to)
                    {
                        out.push(ProgramNote {
                            code: TURNED,
                            toolpaths: vec![t.id.clone()],
                            message: format!(
                                "Setup \"{next}\" needs the part held another way than Setup \
                                 \"{last}\", and the program does not stop between them. Add a \
                                 Manual NC toolpath of the kind Stop at the end of \"{last}\" or \
                                 at the start of \"{next}\"",
                                next = s.name,
                                last = b.name,
                            ),
                        });
                    }
                    before = Some((s, m));
                }
                stopped = false;
            }
        }
        out
    }

    /// The Setups, by id, whose work zero must be set again in an offset that
    /// an earlier Setup used, and a finding for each of them that has no stop
    /// for it (#194).
    fn new_zeros(
        &self,
        setups: &[&Setup],
        moves: &dyn Fn(&Toolpath) -> bool,
    ) -> (Vec<ProgramNote>, BTreeSet<String>) {
        let resolved = resolve_all(&self.project);
        let mut out = Vec::new();
        let mut again = BTreeSet::new();
        let mut uses: BTreeMap<&str, ZeroUse> = BTreeMap::new();
        for &s in setups {
            let Some(r) = resolved.iter().flatten().find(|r| r.id == s.id) else {
                continue;
            };
            let mut first = true;
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                if !moves(t) {
                    if is_stop(t) {
                        uses.values_mut().for_each(|u| u.stopped = true);
                    }
                    continue;
                }
                if std::mem::take(&mut first)
                    && let Some(before) = uses.get(r.work_offset.as_str())
                    && let Some(held) = self.zero_moves(before.resolved, r)
                {
                    if before.stopped {
                        again.insert(s.id.clone());
                    } else if held {
                        // A part held another way has its own finding (#168).
                        out.push(ProgramNote {
                            code: ZERO,
                            toolpaths: vec![t.id.clone()],
                            message: format!(
                                "Setups \"{last}\" and \"{next}\" have the same work offset, \
                                 {offset}, but different work zeros, and the program does not \
                                 stop between them: \"{next}\" would run with the zero of \
                                 \"{last}\". Give \"{next}\" a work offset of its own, or add a \
                                 Manual NC toolpath of the kind Stop between them, where you set \
                                 the zero again",
                                last = before.setup.name,
                                next = s.name,
                                offset = r.work_offset,
                            ),
                        });
                    }
                }
                let now = ZeroUse {
                    setup: s,
                    resolved: r,
                    stopped: false,
                };
                uses.insert(&r.work_offset, now);
            }
        }
        (out, again)
    }

    /// Each Sheet with a work offset in which an earlier Sheet of the program
    /// has cut, with no stop since to change the material (#232). Setups of
    /// other kinds between them change nothing.
    fn new_sheets(&self, setups: &[&Setup], moves: &dyn Fn(&Toolpath) -> bool) -> Vec<ProgramNote> {
        let resolved = resolve_all(&self.project);
        let mut out = Vec::new();
        // The last Sheet that cut in each work offset, with no stop since.
        let mut cut: BTreeMap<&str, &Setup> = BTreeMap::new();
        for &s in setups {
            let sheet = resolved.iter().flatten();
            let sheet = sheet
                .filter(|r| r.kind == SetupKind::Sheet)
                .find(|r| r.id == s.id);
            let mut first = true;
            for t in s.toolpaths.iter().filter(|t| t.is_enabled()) {
                if !moves(t) {
                    if is_stop(t) {
                        cut.clear();
                    }
                    continue;
                }
                let Some(r) = sheet else {
                    continue;
                };
                if std::mem::take(&mut first)
                    && let Some(last) = cut.get(r.work_offset.as_str())
                {
                    out.push(ProgramNote {
                        code: SHEET,
                        toolpaths: vec![t.id.clone()],
                        message: format!(
                            "Setups \"{last}\" and \"{next}\" are two Sheets with the same work \
                             offset, {offset}, and the program does not stop between them to \
                             change the sheet: \"{next}\" would be cut into the material of \
                             \"{last}\". Make a program for each Setup, add a Manual NC toolpath \
                             of the kind Stop at the start of \"{next}\", or give \"{next}\" a work \
                             offset of its own. If both are one piece of material, put their \
                             toolpaths into one Sheet",
                            last = last.name,
                            next = s.name,
                            offset = r.work_offset,
                        ),
                    });
                }
                cut.insert(&r.work_offset, s);
            }
        }
        out
    }

    /// The Setups of a program whose work zero the operator sets again at a
    /// stop.
    pub(super) fn zeros_set_again(&self, chosen: &dyn Fn(&str) -> bool) -> BTreeSet<String> {
        let divided = self.divided();
        let setups = divided.project().setups.iter().map(|s| &**s);
        let setups: Vec<&Setup> = setups.filter(|s| chosen(&s.id)).collect();
        self.new_zeros(&setups, &self.in_program()).1
    }

    /// Whether the work zero of `to` is at another place on the machine than
    /// that of `from`: `None` when it is the same or not known, else whether
    /// the part stays as it is held.
    fn zero_moves(&self, from: &ResolvedSetup, to: &ResolvedSetup) -> Option<bool> {
        // Quick for most Setups: what gives the zero is the same.
        let stock = |r: &ResolvedSetup| match &r.stock {
            Some(StockSpec::FromPrevious) => r.carried_stock.clone(),
            s => s.clone(),
        };
        let as_before = from.kind == to.kind
            && from.geometry == to.geometry
            && from.orientation == to.orientation
            && stock(from) == stock(to)
            && from.zero == to.zero
            && from.sheet == to.sheet;
        if from.id == to.id || as_before {
            return None;
        }
        if !self.mount(Some(from))?.stays_for(&self.mount(Some(to))?) {
            return Some(false);
        }
        let (a, b) = (self.zero_at(from)?, self.zero_at(to)?);
        let apart = (0..3).any(|i| (a[i] - b[i]).abs() > ONE_ZERO);
        apart.then_some(true)
    }

    /// The work zero in the model as the Setup turns and scales it. On a
    /// rotary axis only its X counts: Y and Z are the axis. Of a Sheet it is
    /// from its front left corner on the table.
    fn zero_at(&self, r: &ResolvedSetup) -> Option<[f64; 3]> {
        if r.kind == SetupKind::Sheet {
            return crate::sheet::zero_on_table(r);
        }
        let f = SetupFrame::new(r, self.setup_bodies(r).ok()?).ok()?;
        if r.kind.is_rotary() {
            return Some([f.zero_x?, 0.0, 0.0]);
        }
        let o = f.to_work.apply_point(Point3::new(0.0, 0.0, 0.0));
        Some([-o.x(), -o.y(), -o.z()])
    }

    /// The toolpaths of each tool that has no number: every one of them, so
    /// that each shows the finding.
    fn missing_numbers(
        &self,
        setups: &[&Setup],
        moves: &dyn Fn(&Toolpath) -> bool,
    ) -> Vec<ProgramNote> {
        let mut out: Vec<(&Tool, ProgramNote)> = Vec::new();
        for t in setups
            .iter()
            .flat_map(|s| s.toolpaths.iter())
            .filter(|t| moves(t))
        {
            let Some(tool) = self.tools.get(t.tool_ref()).filter(|t| t.number == 0) else {
                continue;
            };
            if let Some((_, n)) = out.iter_mut().find(|(x, _)| same_tool(x, tool)) {
                n.toolpaths.push(t.id.clone());
                continue;
            }
            let note = ProgramNote {
                code: NO_NUMBER,
                toolpaths: vec![t.id.clone()],
                message: format!(
                    "the tool \"{}\" (toolpath \"{}\") has no number, so the program cannot name \
                     it to the machine or to you. Give it a number from 1 in its tool library",
                    tool_name(tool),
                    t.name
                ),
            };
            out.push((tool, note));
        }
        out.into_iter().map(|(_, n)| n).collect()
    }

    /// For each number that different tools have, the first toolpath of each
    /// of those tools.
    fn shared_numbers(
        &self,
        setups: &[&Setup],
        moves: &dyn Fn(&Toolpath) -> bool,
    ) -> Vec<ProgramNote> {
        let mut by_number: BTreeMap<u32, Vec<(&Tool, &Toolpath)>> = BTreeMap::new();
        for t in setups
            .iter()
            .flat_map(|s| s.toolpaths.iter())
            .filter(|t| moves(t))
        {
            let Some(tool) = self.tools.get(t.tool_ref()) else {
                continue;
            };
            if tool.number == 0 {
                continue; // it has none: `missing_numbers`
            }
            let tools = by_number.entry(tool.number).or_default();
            if !tools.iter().any(|(x, _)| same_tool(x, tool)) {
                tools.push((tool, t));
            }
        }
        by_number
            .into_iter()
            .filter(|(_, tools)| tools.len() > 1)
            .map(|(number, tools)| {
                let list: Vec<String> = tools
                    .iter()
                    .map(|(tool, t)| format!("\"{}\" (toolpath \"{}\")", tool_name(tool), t.name))
                    .collect();
                ProgramNote {
                    code: NUMBER,
                    toolpaths: tools.iter().map(|(_, t)| t.id.clone()).collect(),
                    message: format!(
                        "different tools have the number {number}: {}. The program would go from \
                         the one to the other without a tool change; give each tool a number of \
                         its own in its tool library",
                        list.join(" and ")
                    ),
                }
            })
            .collect()
    }
}
