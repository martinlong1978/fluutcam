// SPDX-License-Identifier: MIT OR Apache-2.0

//! The fixtures over a whole program (#158, D08 §7, D11 §5): what turns
//! with A against what stands on the table, and the way from one Setup to
//! the next.
//!
//! **What stands on the table when.** Nobody can touch the machine while
//! the program runs. So a fixture is there from the last stop before its
//! Setup to the first stop after it, and a stop is a manual NC item of the
//! kind `stop`: an optional stop may be switched off, and a tool change need
//! not wait. In particular the turn to the index angle of a Setup comes
//! before its first toolpath, so its fixtures are there during that turn,
//! unless the Setup starts with a stop, and so are those of the Setup
//! before, unless that one ends with a stop.
//!
//! **What A does.** An indexed Setup turns once, from where A stands to its
//! angle, and never while it cuts: jaws that touch its stock at that angle
//! are no finding by themselves. A rotary Setup turns with its moves. Where
//! A stands before the first Setup that turns is not known. A fixture that
//! holds the part at the angle of that Setup was closed on it at that angle,
//! so there was nothing left to turn; any other one is checked for a turn
//! from anywhere.

use super::{Session, SetupKind, carried_from, rotary_out};
use crate::fixture::turn::{HOLDS, Meeting, Section, Still, Turning, still};
use crate::fixture::{FixtureShape, Held, check};
use crate::frame::SetupFrame;
use crate::graph::NodeId;
use crate::sim::{SimNote, assembly};
use fluut_cam::control::Back;
use fluut_model::Diagnostic;
use fluut_model::params::{PValue, ToolpathTypeId};
use fluut_model::project::{Fixture, Orientation, StockSpec, Toolpath};
use fluut_model::resolve::resolve;
use fluut_model::setup::{ResolvedSetup, resolve_all};
use fluut_path::{FeedRef, Motion, Segment, ToolpathResult};
use fluut_post::Approach;
use fluut_sim::{Assembly, TriDexel};
use std::sync::Arc;

/// What to do about a fixture that is there before and after a turn.
const BOTH_STOPS: &str = "; to take it off or open it for the turn, add a manual NC stop before \
    the turn, at the end of the Setup before, and one after it, at the start of this Setup";

/// Angles nearer than this are the same, degrees.
const SAME_ANGLE: f64 = 1e-6;

type Range = (f64, f64);

/// Turns of A, each with whether it is certain that the axis makes it.
type Turns = Vec<(Range, bool)>;

/// How sure a finding is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Sure {
    /// It depends on something FluutCAM does not know.
    Maybe,
    /// It happens when the Setups run in one program as it is.
    OneProgram,
    /// It happens.
    Always,
}

/// A finding about the fixtures of a program.
#[derive(Debug, Clone)]
pub(super) struct TableNote {
    /// The Setup, by its number in the project.
    pub setup: usize,
    /// The toolpath it belongs to; `None` in a Setup without one.
    pub toolpath: Option<String>,
    pub sure: Sure,
    kind: Kind,
    /// It is about a jaw of a vise.
    vise: bool,
    message: String,
    place: Option<[f64; 3]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Turn,
    Overlap,
    Left,
    Change,
}

impl TableNote {
    /// The finding as an error or a warning.
    pub fn diagnostic(&self, error: bool) -> Diagnostic {
        let m = &self.message;
        let d = match self.kind {
            Kind::Turn if error => {
                Diagnostic::error("setup.fixtures.turn", format!("the part turns into {m}"))
            }
            Kind::Turn => {
                Diagnostic::warning("setup.fixtures.turn", format!("the part turns into {m}"))
            }
            Kind::Overlap => Diagnostic::warning(
                "setup.fixtures.overlap",
                format!("a fixture on the table reaches into {m}"),
            ),
            Kind::Left => Diagnostic::warning("setup.fixtures.left", format!("the tool meets {m}")),
            Kind::Change => Diagnostic::warning(
                "setup.fixtures.change",
                format!("the fixtures change and the program does not stop: {m}"),
            ),
        };
        match &self.toolpath {
            Some(t) => d.on(t),
            None => d,
        }
    }

    /// The finding for a simulation; `None` for one that is not about a
    /// place.
    pub fn sim_note(&self) -> Option<SimNote> {
        (self.kind != Kind::Change).then(|| SimNote {
            diagnostic: self.diagnostic(self.sure == Sure::Always),
            place: self.place,
        })
    }
}

/// A body that turns with A.
struct Body {
    name: &'static str,
    shape: Turning,
    /// The shape is the body's own, not a box round it.
    exact: bool,
    /// The Setups whose toolpaths can have cut it before.
    cut_by: Vec<usize>,
    /// It is the stock that the Setup looked at starts with.
    start: bool,
}

/// A toolpath that moves the tool.
struct Move {
    id: String,
    result: Option<Arc<ToolpathResult>>,
    tool: Option<Assembly>,
    safety: f64,
    /// No stop comes before it in its Setup.
    before_stop: bool,
}

/// A Setup as the fixtures see it.
struct Stage {
    id: String,
    kind: SetupKind,
    offset: String,
    orientation: Orientation,
    index: f64,
    zero_x: Option<f64>,
    held: Held,
    fixtures: Vec<Fixture>,
    /// The fixtures at A = 0, or as they stand.
    shapes: Vec<FixtureShape>,
    stock: Option<Turning>,
    /// The stock's shape is its own, not a box round it.
    stock_exact: bool,
    part: Option<Turning>,
    /// The Setups whose stock this one takes over, by number.
    carries: Vec<usize>,
    moves: Vec<Move>,
    /// A stop before the first move of the tool, after the last one, and
    /// anywhere.
    stop_first: bool,
    stop_last: bool,
    stop_any: bool,
}

/// The Setups of a program with their fixtures.
pub(super) struct Table {
    /// Every Setup of the project; `None` for one with an error.
    stages: Vec<Option<Stage>>,
    /// The Setups in the program, in order.
    program: Vec<usize>,
    /// The rotary axis takes the nearest angle.
    nearest: bool,
}

pub(super) fn is_stop(t: &Toolpath) -> bool {
    t.kind() == ToolpathTypeId::ManualNc
        && matches!(t.params.get("passes.kind"), Some(PValue::Enum(k)) if k == "stop")
}

fn a_box(name: &str) -> &'static str {
    match name {
        "clamp" => "clamp that turns with A",
        "vise" => "vise that turns with A",
        "chuck" => "chuck",
        "tailstock" => "tailstock",
        _ => "fixture that turns with A",
    }
}

/// The turns the axis makes from `from` to `to` degrees, each with whether
/// it is certain. An axis that takes the nearest angle goes the short way;
/// half a turn it goes as written, and perhaps the other way.
fn turns(from: f64, to: f64, nearest: bool) -> Turns {
    let mut by = to - from;
    if nearest && by.abs() > 180.0 + 1e-9 {
        by -= 360.0 * (by / 360.0).round();
    }
    if by.abs() <= SAME_ANGLE {
        return Vec::new();
    }
    let mut out = vec![((from, from + by), true)];
    if nearest && (by.abs() - 180.0).abs() <= SAME_ANGLE {
        out.push(((from, from - by), false));
    }
    out
}

/// The angles A passes in the moves of `r`, and the first and the last one.
fn angles(r: &ToolpathResult, nearest: bool) -> Option<(Turns, f64, f64)> {
    let mut out = Turns::new();
    let mut add = |(range, certain): (Range, bool)| {
        let (lo, hi) = (range.0.min(range.1), range.0.max(range.1));
        // A long spiral is one range, not one for each of its lines.
        match out.last_mut() {
            Some((l, c)) if *c == certain && lo <= l.1 + SAME_ANGLE && hi >= l.0 - SAME_ANGLE => {
                *l = (l.0.min(lo), l.1.max(hi));
            }
            _ => out.push(((lo, hi), certain)),
        }
    };
    let mut ends: Option<(f64, f64)> = None;
    for s in r.segments() {
        let (Some(a), Some(b)) = (s.start().and_then(|p| p.a), s.end().and_then(|p| p.a)) else {
            continue;
        };
        ends = Some((ends.map_or(a, |e| e.0), b));
        let rapid = s
            .motion()
            .is_some_and(|m| m.motion == Motion::Rapid || m.feed == FeedRef::Rapid);
        if rapid && nearest {
            turns(a, b, true).into_iter().for_each(&mut add);
        } else {
            add(((a, b), true));
        }
    }
    ends.map(|(a, b)| (out, a, b))
}

/// Where the tool is at the start of `r` and at its end.
fn ends(r: &ToolpathResult) -> Option<([f64; 3], [f64; 3])> {
    let at = |p: &fluut_path::AxisPos| [p.xyz.x(), p.xyz.y(), p.xyz.z()];
    let first = r.segments().find_map(Segment::start)?;
    let last = r.segments().filter_map(Segment::end).last()?;
    Some((at(first), at(last)))
}

/// The largest radius of the tool with its shank and holder.
fn widest(t: &Assembly) -> f64 {
    let holder = t.holder.map_or(0.0, |h| h.0);
    t.tool.radius.max(t.shank.unwrap_or(0.0)).max(holder)
}

/// The first material of `start` on the table's box `t` over the `turns`,
/// each column of it `half` mm to both sides in Y; with a `half` of 0 only
/// the rays of the stock count, which are material for certain. The stock
/// lies as it is at `at` degrees.
fn material(
    start: &TriDexel,
    t: &Still,
    turns: &[(Range, bool)],
    at: f64,
    half: f64,
) -> Option<Meeting> {
    let near = |r: Range| 0.0_f64.clamp(r.0, r.1);
    let reach = libm::hypot(near(t[1]), near(t[2]));
    let cell = 0.5 * start.res;
    fluut_sim::columns(start, t[0])
        .filter(|(x, ..)| half > 0.0 || (*x > t[0].0 && *x < t[0].1))
        .filter(|(_, y, z)| libm::hypot(y.abs() + half, z.0.abs().max(z.1.abs())) > reach)
        .find_map(|(x, y, z)| {
            let column = Turning {
                x: (x - cell, x + cell),
                section: Section::Bar((y - half, y + half), z),
            };
            turns.iter().find_map(|((a, b), _)| {
                let m = column.meets(t, (a - at, b - at))?;
                Some(Meeting { a: m.a + at, ..m })
            })
        })
}

impl Stage {
    fn new(
        s: &fluut_model::project::Setup,
        r: &ResolvedSetup,
        f: &SetupFrame,
        moves: Vec<Move>,
        stops: (bool, bool, bool),
        carries: Vec<usize>,
    ) -> Stage {
        let at_zero = Held {
            index_deg: 0.0,
            ..f.held
        };
        let spec = match &r.stock {
            Some(StockSpec::FromPrevious) => &r.carried_stock,
            own => own,
        };
        let (stock, part) = match (&f.rotary, &f.index) {
            (Some(c), _) => (
                Some(Turning::round(c.stock_radius, c.stock_x)),
                Some(Turning::round(c.model_r.1, c.model_x)),
            ),
            (None, Some(i)) => (
                Some(match i.cylinder {
                    Some((radius, x)) => Turning::round(radius, x),
                    None => Turning::bar(&f.held.at_zero),
                }),
                Some(Turning::bar(&i.part_at_zero)),
            ),
            (None, None) => (None, None),
        };
        // A part inside the stock says nothing more than the stock.
        let part = part.filter(|p| stock.as_ref().is_none_or(|s| !s.holds(p)));
        Stage {
            id: s.id.clone(),
            kind: r.kind,
            offset: r.work_offset.clone(),
            orientation: r.orientation.clone(),
            index: f.index.map_or(0.0, |i| i.angle),
            zero_x: f.zero_x,
            shapes: r
                .fixtures
                .iter()
                .flat_map(|x| FixtureShape::of(x, &at_zero))
                .collect(),
            held: f.held,
            fixtures: r.fixtures.clone(),
            stock,
            stock_exact: !matches!(spec, Some(StockSpec::Body { .. })),
            part,
            carries,
            moves,
            stop_first: stops.0,
            stop_last: stops.1,
            stop_any: stops.2,
        }
    }

    /// The fixtures as they lie with A at `deg`.
    fn shapes_at(&self, deg: f64) -> Vec<FixtureShape> {
        let held = Held {
            index_deg: deg,
            ..self.held
        };
        self.fixtures
            .iter()
            .flat_map(|x| FixtureShape::of(x, &held))
            .collect()
    }

    /// Whether a fixture of `kind` of this Setup stands on the table.
    fn has_still(&self, kind: &str) -> bool {
        let mut shapes = self.shapes.iter();
        shapes.any(|f| f.kind() == kind && !f.turns())
    }

    /// Whether `t` is closed on the stock or the part with A at `deg`.
    fn is_held(&self, t: &Still, deg: f64) -> bool {
        self.stock
            .iter()
            .chain(&self.part)
            .any(|b| b.reach(t, deg).is_some_and(|d| d >= -HOLDS))
    }

    /// What turns with A in this Setup, `shift` mm further along X.
    fn bodies(&self, shift: f64, cut_by: Vec<usize>, start: bool) -> Vec<Body> {
        let mut out = Vec::new();
        let workpiece = [
            ("stock", &self.stock, self.stock_exact),
            ("part", &self.part, false),
        ];
        for (name, shape, exact) in workpiece {
            if let Some(shape) = shape {
                out.push(Body {
                    name,
                    shape: shape.clone().shifted(shift),
                    exact,
                    cut_by: if name == "stock" {
                        cut_by.clone()
                    } else {
                        Vec::new()
                    },
                    start: start && name == "stock",
                });
            }
        }
        out.extend(self.shapes.iter().filter_map(|f| {
            Some(Body {
                name: a_box(f.kind()),
                shape: Turning::of(f)?.shifted(shift),
                exact: true,
                cut_by: Vec::new(),
                start: false,
            })
        }));
        out
    }
}

/// A fixture on the table during a turn.
struct Standing {
    kind: &'static str,
    shape: Still,
    sure: Sure,
    /// What the program needs so that it is not there.
    advice: String,
}

/// What a turning body met.
struct Met {
    sure: Sure,
    meeting: Meeting,
    body: &'static str,
    but: &'static str,
}

impl Session {
    /// The Setups with their fixtures, as the program of the Setups that
    /// `chosen` accepts; `None` when none of them has a fixture.
    pub(super) fn table(&self, chosen: &dyn Fn(&str) -> bool) -> Option<Table> {
        let resolved = resolve_all(&self.project);
        let program: Vec<usize> = (0..resolved.len())
            .filter(|&i| resolved[i].is_ok() && chosen(&self.project.setups[i].id))
            .collect();
        let has = |i: &usize| resolved[*i].as_ref().is_ok_and(|r| !r.fixtures.is_empty());
        if !program.iter().any(has) {
            return None;
        }
        let graph = self.graph();
        let result = |id: &str| self.result_for(graph.hash(&NodeId::Result(id.to_owned()))?);
        let divided = self.divided();
        let in_program = self.in_program();
        let stages = divided
            .project()
            .setups
            .iter()
            .zip(&resolved)
            .map(|(s, r)| {
                let r = r.as_ref().ok()?;
                let f = self
                    .setup_bodies(r)
                    .and_then(|b| SetupFrame::new(r, b))
                    .ok()?;
                let on = || s.toolpaths.iter().filter(|t| t.is_enabled());
                let is_move = |t: &&Toolpath| in_program(t);
                let first = on().position(|t| is_move(&t));
                let last = on().enumerate().filter(|(_, t)| is_move(t)).last();
                let last = last.map(|(i, _)| i);
                let stop = |from: Option<usize>, to: Option<usize>| {
                    on().enumerate().any(|(i, t)| {
                        is_stop(t) && from.is_none_or(|f| i > f) && to.is_none_or(|l| i < l)
                    })
                };
                let moves = on()
                    .enumerate()
                    .filter(|(_, t)| is_move(t))
                    .map(|(i, t)| {
                        let tool = self.tools.get(t.tool_ref());
                        let path = result(&t.id);
                        // Where the control moves the tool aside, it is there
                        // that it can meet a fixture (#197).
                        let way = path.as_ref().zip(tool).and_then(|(r, tl)| {
                            crate::sim::moved(t, tl, r, Back::Low).ok().flatten()
                        });
                        Move {
                            id: t.id.clone(),
                            result: way.map(|w| Arc::new(w.result)).or(path),
                            tool: tool.and_then(assembly),
                            safety: tool.map_or(0.0, |tl| {
                                resolve(&t.params, tl, r.material.as_deref())
                                    .linking
                                    .safety_distance
                                    .max(0.0)
                            }),
                            before_stop: !stop(None, Some(i)),
                        }
                    })
                    .collect();
                // The Setups its stock comes from.
                let mut carries = Vec::new();
                let mut at = carried_from(r);
                while let Some(i) = at.and_then(|id| self.project.setup_index(id)) {
                    if carries.contains(&i) {
                        break;
                    }
                    carries.push(i);
                    at = resolved[i].as_ref().ok().and_then(carried_from);
                }
                let stops = (stop(None, first), stop(last, None), stop(None, None));
                Some(Stage::new(s, r, &f, moves, stops, carries))
            });
        Some(Table {
            stages: stages.collect(),
            nearest: self
                .project_machine()
                .is_ok_and(|m| rotary_out(&m).takes_nearest()),
            program,
        })
    }
}

impl Table {
    /// The Setup at `place` in the program.
    fn stage(&self, place: usize) -> Option<&Stage> {
        self.stages[self.program[place]].as_ref()
    }

    /// What to add to X in the Setup `from` to get X in the Setup `to`, for
    /// the same place on the machine: 0 with the same work offset; else, on
    /// the same axis, the part has stayed where it is. `None` when it is not
    /// known.
    fn shift(from: &Stage, to: &Stage) -> Option<f64> {
        if from.offset == to.offset {
            return Some(0.0);
        }
        let (a, b) = (from.zero_x?, to.zero_x?);
        (from.orientation == to.orientation).then_some(a - b)
    }

    /// The Setups before the one at `place` whose fixtures are still there:
    /// no stop since then. The nearest first, each with its shift along X.
    fn left(&self, place: usize) -> Vec<(&Stage, usize, f64)> {
        let mut out = Vec::new();
        let Some(to) = self.stage(place) else {
            return out;
        };
        for p in (0..place).rev() {
            let Some(s) = self.stage(p) else { continue };
            if s.stop_last {
                break;
            }
            if let Some(by) = Table::shift(s, to) {
                out.push((s, self.program[p], by));
            }
            if s.stop_any {
                break;
            }
        }
        out
    }

    /// Whether some of the material on the line through `p` along X from
    /// `x.0` to `x.1`, in the frame of the Setup `to` at A = 0, was in no
    /// toolpath's reach.
    fn uncut(&self, to: &Stage, cut_by: &[usize], x: Range, p: (f64, f64)) -> bool {
        const HAIR: f64 = 1e-6;
        let mut cut: Vec<Range> = Vec::new();
        for s in cut_by.iter().map(|&i| &self.stages[i]) {
            let Some(s) = s else { return false };
            let Some(by) = Table::shift(s, to) else {
                return false;
            };
            let (sn, cs) = fluut_cam::stock::sin_cos_deg(s.index);
            let (y, z) = (cs * p.0 - sn * p.1, sn * p.0 + cs * p.1);
            for m in &s.moves {
                let (Some(r), Some(tool)) = (&m.result, &m.tool) else {
                    return false;
                };
                let (b, wide) = (r.stats().bounds, tool.tool.radius + HAIR);
                let reached = !b.is_empty()
                    && (s.kind == SetupKind::Rotary
                        || (y >= b.min.y() - wide
                            && y <= b.max.y() + wide
                            && z >= b.min.z() - HAIR));
                if reached {
                    cut.push((b.min.x() - wide + by, b.max.x() + wide + by));
                }
            }
        }
        cut.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut from = x.0;
        for c in cut {
            if c.0 > from {
                break;
            }
            from = from.max(c.1);
        }
        from < x.1
    }

    /// The surest meeting of one of `bodies` with `t` over `turns` in the
    /// Setup `s`, at most as sure as `sure`. `start`: the stock as an earlier Setup left it,
    /// and the angle it lies at.
    fn meet(
        &self,
        s: &Stage,
        t: &Still,
        sure: Sure,
        bodies: &[Body],
        turns: &[(Range, bool)],
        start: Option<(&TriDexel, f64)>,
    ) -> Option<Met> {
        let mut best: Option<Met> = None;
        for body in bodies {
            for (turn, certain) in turns {
                let Some(mut meeting) = body.shape.meets(t, *turn) else {
                    continue;
                };
                let mut but = if !certain {
                    ", if the axis goes that way round"
                } else if !body.exact {
                    " (it counts as the box or the cylinder round it)"
                } else {
                    ""
                };
                let x = (body.shape.x.0.max(t[0].0), body.shape.x.1.min(t[0].1));
                let p = (meeting.on_body[1], meeting.on_body[2]);
                if !body.cut_by.is_empty() && !self.uncut(s, &body.cut_by, x, p) {
                    const CUT: &str = ", unless an earlier toolpath has cut that material away";
                    match start.filter(|_| body.start) {
                        // The simulation has the stock as it is.
                        Some((d, at)) => {
                            let turn = [(*turn, *certain)];
                            if let Some(m) = material(d, t, &turn, at, 0.0) {
                                meeting = m;
                                if *certain {
                                    but = "";
                                }
                            } else if material(d, t, &turn, at, 0.5 * d.res).is_some() {
                                but = CUT;
                            } else {
                                continue;
                            }
                        }
                        None => but = CUT,
                    }
                }
                let sure = if but.is_empty() { sure } else { Sure::Maybe };
                if best.as_ref().is_none_or(|b| sure > b.sure) {
                    best = Some(Met {
                        sure,
                        meeting,
                        body: body.name,
                        but,
                    });
                }
            }
        }
        best
    }

    /// Every finding about the Setups of the program. `only`: for the
    /// simulation of that Setup alone, with the stock it starts from.
    pub fn notes(&self, only: Option<(usize, Option<&TriDexel>)>) -> Vec<TableNote> {
        let mut out = Vec::new();
        // Where A stands; `None` until it is known.
        let mut at: Option<f64> = None;
        for place in 0..self.program.len() {
            let Some(s) = self.stage(place) else {
                at = None;
                continue;
            };
            let number = self.program[place];
            let wanted = only.is_none_or(|(i, _)| i == number);
            let first = out.len();
            let start = only.and_then(|(_, d)| d).map(|d| (d, s.index));
            if wanted {
                self.changed(place, s, &mut out);
                self.left_over(place, s, at, &mut out);
            }
            match s.kind {
                SetupKind::ThreeAxis | SetupKind::Sheet => {}
                SetupKind::Indexed => {
                    if wanted {
                        self.index_turn(place, s, at, start, &mut out);
                    }
                    at = Some(s.index);
                }
                SetupKind::Rotary => {
                    at = self.rotary(place, s, at, start, wanted, &mut out);
                }
            }
            one_of_a_vise(&mut out, first);
        }
        out
    }

    /// Everything that turns with A at the start of the Setup `s`: its own
    /// stock, part and fixtures, and those of the Setups before it that are
    /// still there.
    fn turning(s: &Stage, left: &[(&Stage, usize, f64)]) -> Vec<Body> {
        let mut out = s.bodies(0.0, s.carries.clone(), true);
        for (l, number, by) in left {
            let mut cut_by = l.carries.clone();
            cut_by.push(*number);
            // The stock that `s` took over is there already.
            let taken = |b: &Body| b.name == "stock" && s.carries.contains(number);
            out.extend(
                l.bodies(*by, cut_by, false)
                    .into_iter()
                    .filter(|b| !taken(b)),
            );
        }
        out
    }

    /// The turn to the index angle of `s`, from `at`.
    fn index_turn(
        &self,
        place: usize,
        s: &Stage,
        at: Option<f64>,
        start: Option<(&TriDexel, f64)>,
        out: &mut Vec<TableNote>,
    ) {
        let left = self.left(place);
        let bodies = Table::turning(s, &left);
        let before = place.checked_sub(1).and_then(|p| self.stage(p));
        let turn = match at {
            Some(a) => turns(a, s.index, self.nearest),
            None => vec![((s.index, s.index + 360.0), true)],
        };
        // Nothing before this Setup turns A: the operator left it somewhere.
        let first =
            at.is_none() && !(0..place).any(|p| self.stage(p).is_some_and(|b| b.kind.is_rotary()));
        let mut standing: Vec<Standing> = Vec::new();
        for f in &s.shapes {
            let Some(t) = still(f) else { continue };
            let holds = s.is_held(&t, s.index);
            let stands = |kept: &[(&Stage, usize, f64)]| {
                kept.iter()
                    .any(|(l, _, by)| l.shapes.iter().any(|g| g.clone().shifted(*by).same(f)))
            };
            let holds_before = before.is_some_and(|b| {
                Table::shift(b, s).is_some_and(|by| {
                    let t: Still = [(t[0].0 - by, t[0].1 - by), t[1], t[2]];
                    b.is_held(&t, b.index)
                })
            });
            let id = &s.id;
            let (sure, advice) = if first {
                if s.stop_first || holds {
                    continue;
                }
                let a = s.index;
                (
                    Sure::Maybe,
                    format!(", unless A is at {a} when the program starts"),
                )
            } else if stands(&left) {
                let grips = holds || holds_before;
                (
                    if grips {
                        Sure::OneProgram
                    } else {
                        Sure::Always
                    },
                    BOTH_STOPS.to_owned(),
                )
            } else if s.stop_first {
                // It is put on after the turn, unless it was never taken off.
                let was_there = before.is_some_and(|b| {
                    Table::shift(b, s)
                        .is_some_and(|by| b.shapes.iter().any(|g| g.clone().shifted(by).same(f)))
                });
                if !was_there || holds || holds_before {
                    continue;
                }
                (
                    Sure::Maybe,
                    ", unless it is taken off at the stop before the turn".to_owned(),
                )
            } else {
                let placed = before.is_some_and(|b| b.stop_last) && !holds;
                (
                    if placed {
                        Sure::Always
                    } else {
                        Sure::OneProgram
                    },
                    if left.iter().any(|(l, ..)| l.has_still(f.kind())) {
                        // Most likely the same one, closed again: a vise
                        // goes by the stock as it lies.
                        BOTH_STOPS.to_owned()
                    } else {
                        format!(
                            "; to put it on after the turn, add a manual NC stop at the \
                                 start of Setup `{id}`"
                        )
                    },
                )
            };
            standing.push(Standing {
                kind: f.kind(),
                shape: t,
                sure: if at.is_some() { sure } else { Sure::Maybe },
                advice,
            });
        }
        self.standing_left(s, &left, at.is_some(), &mut standing);
        let toolpath = s.moves.first().map(|m| m.id.clone());
        let way = match at {
            Some(a) => format!("on the turn from A {a} to A {}", s.index),
            None => format!("on the turn to A {}", s.index),
        };
        let mut met = Vec::new();
        for f in &standing {
            if let Some(m) = self.meet(s, &f.shape, f.sure, &bodies, &turn, start) {
                met.push(f.shape);
                out.push(TableNote {
                    setup: self.program[place],
                    toolpath: toolpath.clone(),
                    sure: m.sure,
                    kind: Kind::Turn,
                    vise: f.kind == "vise",
                    message: turn_text(&m, f, &format!("{way} before Setup `{}`", s.id)),
                    place: Some(m.meeting.at),
                });
            }
        }
        // A fixture that is inside something as the Setup is cut.
        for f in &s.shapes {
            let Some(t) = still(f).filter(|t| !met.contains(t)) else {
                continue;
            };
            let deepest = s
                .bodies(0.0, s.carries.clone(), true)
                .into_iter()
                .filter(|b| b.exact && b.cut_by.is_empty())
                .filter_map(|b| Some((b.shape.reach(&t, s.index)?, b.name)))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            if let Some((depth, body)) = deepest.filter(|d| d.0 > HOLDS) {
                out.push(TableNote {
                    setup: self.program[place],
                    toolpath: toolpath.clone(),
                    sure: Sure::Maybe,
                    kind: Kind::Overlap,
                    vise: f.kind() == "vise",
                    message: format!(
                        "the {body}: the {} goes {depth:.3} mm into it as it lies at A {}; check \
                         the size and the place of the fixture",
                        f.kind(),
                        s.index
                    ),
                    place: Some(std::array::from_fn(|i| 0.5 * (t[i].0 + t[i].1))),
                });
            }
        }
    }

    /// Adds the fixtures of the Setups before `s` that are still there and
    /// are not fixtures of `s`.
    fn standing_left(
        &self,
        s: &Stage,
        left: &[(&Stage, usize, f64)],
        known: bool,
        out: &mut Vec<Standing>,
    ) {
        for (l, _, by) in left {
            for g in &l.shapes {
                let g = g.clone().shifted(*by);
                let Some(t) = still(&g) else { continue };
                if s.shapes.iter().any(|f| f.same(&g)) || out.iter().any(|f| f.shape == t) {
                    continue;
                }
                out.push(Standing {
                    kind: g.kind(),
                    shape: t,
                    sure: if known { Sure::OneProgram } else { Sure::Maybe },
                    advice: format!(
                        "; it is a fixture of Setup `{0}`: to take it off before the turn, add a \
                         manual NC stop at the end of Setup `{0}`",
                        l.id
                    ),
                });
            }
        }
    }

    /// The turns of a rotary Setup: from `at` to its first angle, and those
    /// of its moves. Gives the angle A stands at after it.
    fn rotary(
        &self,
        place: usize,
        s: &Stage,
        mut at: Option<f64>,
        start: Option<(&TriDexel, f64)>,
        wanted: bool,
        out: &mut Vec<TableNote>,
    ) -> Option<f64> {
        let left = if s.stop_first {
            Vec::new()
        } else {
            self.left(place)
        };
        let bodies = Table::turning(s, &left);
        let mut standing: Vec<Standing> = s
            .shapes
            .iter()
            .filter_map(|f| {
                Some(Standing {
                    kind: f.kind(),
                    shape: still(f)?,
                    sure: Sure::Always,
                    advice: String::new(),
                })
            })
            .collect();
        let own = standing.len();
        self.standing_left(s, &left, true, &mut standing);
        // The surest finding so far for each fixture, and its note.
        let mut found: Vec<Option<TableNote>> = standing.iter().map(|_| None).collect();
        for m in &s.moves {
            let Some(r) = &m.result else {
                at = None;
                continue;
            };
            // One that does not move A leaves it where it is.
            let Some((ways, first, last)) = angles(r, self.nearest) else {
                continue;
            };
            let to_first = match at {
                Some(a) => turns(a, first, self.nearest),
                None => vec![((first, first + 360.0), true)],
            };
            let known = at.is_some();
            at = Some(last);
            if !wanted {
                continue;
            }
            for (i, f) in standing.iter().enumerate() {
                if i >= own && !m.before_stop {
                    continue;
                }
                let of_moves = self.meet(s, &f.shape, f.sure, &bodies, &ways, start);
                let sure = if known { f.sure } else { Sure::Maybe };
                let of_link = self.meet(s, &f.shape, sure, &bodies, &to_first, start);
                // The surest of the two; of the same, the one that is first.
                let (met, way) = match (of_link, of_moves) {
                    (Some(l), Some(w)) if w.sure > l.sure => (w, ""),
                    (Some(l), _) => (l, "on the turn to where the toolpath starts"),
                    (None, Some(w)) => (w, ""),
                    (None, None) => continue,
                };
                if found[i].as_ref().is_some_and(|n| n.sure >= met.sure) {
                    continue;
                }
                let maybe = if !known && !way.is_empty() {
                    ", if A passes there"
                } else {
                    ""
                };
                found[i] = Some(TableNote {
                    setup: self.program[place],
                    toolpath: Some(m.id.clone()),
                    sure: met.sure,
                    kind: Kind::Turn,
                    vise: f.kind == "vise",
                    message: turn_text(&met, f, &format!("{way}{maybe}")),
                    place: Some(met.meeting.on_body),
                });
            }
        }
        out.extend(found.into_iter().flatten());
        at
    }

    /// The toolpaths of `s` against the fixtures of the Setups before it
    /// that the program gives no time to take off.
    fn left_over(&self, place: usize, s: &Stage, at: Option<f64>, out: &mut Vec<TableNote>) {
        if s.stop_first {
            return;
        }
        let deg = match s.kind {
            SetupKind::ThreeAxis | SetupKind::Sheet => at.unwrap_or(0.0),
            SetupKind::Indexed => s.index,
            SetupKind::Rotary => 0.0,
        };
        for (l, _, by) in self.left(place) {
            // By their place at A = 0: those of `s` are checked already.
            let shapes: Vec<FixtureShape> = l
                .shapes
                .iter()
                .zip(l.shapes_at(deg))
                .filter(|(g, _)| {
                    let g = (*g).clone().shifted(by);
                    !s.shapes.iter().any(|f| f.same(&g))
                })
                .map(|(_, g)| g.shifted(by))
                .collect();
            if shapes.is_empty() {
                continue;
            }
            for m in s.moves.iter().filter(|m| m.before_stop) {
                let (Some(r), Some(tool)) = (&m.result, &m.tool) else {
                    continue;
                };
                let turning = s.kind == SetupKind::Rotary;
                if let Some(hit) = check::finding(&shapes, r, tool, turning) {
                    out.push(TableNote {
                        setup: self.program[place],
                        toolpath: Some(m.id.clone()),
                        sure: Sure::Maybe,
                        kind: Kind::Left,
                        vise: false,
                        message: format!(
                            "{}: it is a fixture of Setup `{}`, and the program gives no time to \
                             take it off; add a manual NC stop between the Setups, or the fixture \
                             to Setup `{}`",
                            hit.text(),
                            l.id,
                            s.id
                        ),
                        place: Some(hit.place),
                    });
                }
            }
        }
    }

    /// Clamps and vises that come or go between two Setups with no stop.
    fn changed(&self, place: usize, s: &Stage, out: &mut Vec<TableNote>) {
        if s.stop_first {
            return;
        }
        let left = self.left(place);
        let Some((l, _, by)) = left
            .first()
            .filter(|(_, n, _)| place > 0 && *n == self.program[place - 1])
        else {
            return;
        };
        let boxes = |shapes: &[FixtureShape], by: f64| -> Vec<FixtureShape> {
            let b = |f: &&FixtureShape| matches!(f, FixtureShape::Box { .. });
            let moved = |f: &FixtureShape| f.clone().shifted(by);
            shapes.iter().filter(b).map(moved).collect()
        };
        let (old, new) = (boxes(&l.shapes, *by), boxes(&s.shapes, 0.0));
        let only = |a: &[FixtureShape], b: &[FixtureShape]| {
            let mut kinds: Vec<&str> = a
                .iter()
                .filter(|f| !b.iter().any(|g| g.same(f)))
                .map(FixtureShape::kind)
                .collect();
            kinds.dedup();
            kinds.join(", ")
        };
        let (gone, come) = (only(&old, &new), only(&new, &old));
        let mut what = Vec::new();
        if !gone.is_empty() {
            what.push(format!("only in Setup `{}`: {gone}", l.id));
        }
        if !come.is_empty() {
            what.push(format!("only in Setup `{}`: {come}", s.id));
        }
        if what.is_empty() {
            return;
        }
        out.push(TableNote {
            setup: self.program[place],
            toolpath: s.moves.first().map(|m| m.id.clone()),
            sure: Sure::Maybe,
            kind: Kind::Change,
            vise: false,
            message: format!(
                "{}. The tool goes over all of them on its way to the first toolpath of Setup \
                 `{}`. To change them by hand, add a manual NC stop between the Setups; if all \
                 of them stand there from the start, give them to both Setups",
                what.join("; "),
                s.id
            ),
            place: None,
        });
    }

    /// How the tool goes from the Setup before to the first toolpath of each
    /// Setup of the project. `None` where the straight way there is above
    /// the fixtures of both, or there are none. `turns`: the Z the tool
    /// goes to before A turns at each Setup's start.
    pub fn approaches(&self, turns: &[Option<f64>]) -> Vec<Option<Approach>> {
        let mut out: Vec<Option<Approach>> = self.stages.iter().map(|_| None).collect();
        for place in 1..self.program.len() {
            let i = self.program[place];
            out[i] = self.approach(place, turns.get(i).copied().flatten());
        }
        out
    }

    fn approach(&self, place: usize, turn_z: Option<f64>) -> Option<Approach> {
        let s = self.stage(place)?;
        let (begins, safety) = s.moves.iter().find_map(|m| {
            let (start, _) = ends(m.result.as_ref()?)?;
            Some((start[2], m.safety))
        })?;
        // The Setup the tool comes from, and where it is there.
        let (from, end, reach) = (0..place).rev().find_map(|p| {
            self.stage(p)?.moves.iter().rev().find_map(|m| {
                let (_, end) = ends(m.result.as_ref()?)?;
                Some((p, end, m.tool.as_ref().map_or(f64::INFINITY, widest)))
            })
        })?;
        // The angle A stands at on the way; `None` when it may turn there.
        let deg = match s.kind {
            SetupKind::Rotary => None,
            SetupKind::Indexed => Some(s.index),
            SetupKind::ThreeAxis | SetupKind::Sheet => (0..place)
                .rev()
                .filter_map(|p| self.stage(p))
                .find(|l| l.kind.is_rotary())
                .filter(|l| l.kind == SetupKind::Indexed)
                .map(|l| l.index),
        };
        let mut top: Option<f64> = None;
        let mut known = true;
        for p in (0..=place).rev() {
            let l = self.stage(p)?;
            let by = Table::shift(l, s);
            known &= by.is_some() || (p != from && l.shapes.is_empty());
            // Where the tool ended, in the coordinates of `l`.
            let back = Table::shift(self.stage(from)?, s).unwrap_or(0.0) - by.unwrap_or(0.0);
            let x = (end[0] + back - reach, end[0] + back + reach);
            for f in l.shapes_at(deg.unwrap_or(0.0)) {
                let z = match (&f, deg) {
                    // It turns under the tool at the start of the Setup, and
                    // has turned when the tool goes across.
                    (FixtureShape::Box { max, turns, .. }, Some(_)) if *turns => {
                        let (lo, hi) = f.x_range();
                        let under = s.kind.is_rotary() && lo < x.1 && hi > x.0;
                        if under { f.top() } else { max[2] }
                    }
                    _ => f.top(),
                };
                top = Some(top.map_or(z, |t| t.max(z)));
            }
            // What was there before a stop is gone; the Setup before may
            // have kept its own.
            if p <= from && (l.stop_any || s.stop_first) {
                break;
            }
        }
        let over = top? + safety;
        if !known {
            return Some(Approach::Top);
        }
        let low = end[2].min(begins).min(turn_z.unwrap_or(f64::INFINITY));
        (low < over).then(|| Approach::Over(end[2].max(begins).max(over)))
    }
}

/// Of the notes from `first` on about the same thing and a vise, only the
/// surest: a vise has two jaws, and the stock turns into both.
fn one_of_a_vise(notes: &mut Vec<TableNote>, first: usize) {
    let new = notes.split_off(first);
    let is_best = |i: usize, n: &TableNote| {
        let same = |m: &TableNote| m.vise && m.kind == n.kind;
        !n.vise
            || !new
                .iter()
                .enumerate()
                .any(|(j, m)| same(m) && (m.sure > n.sure || (m.sure == n.sure && j < i)))
    };
    let kept: Vec<TableNote> = new
        .iter()
        .enumerate()
        .filter(|(i, n)| is_best(*i, n))
        .map(|(_, n)| n.clone())
        .collect();
    notes.extend(kept);
}

fn turn_text(m: &Met, f: &Standing, way: &str) -> String {
    let [x, y, z] = m.meeting.at;
    let sep = if way.is_empty() || way.starts_with(',') {
        ""
    } else {
        " "
    };
    format!(
        "the {} on the table: the {} meets it at A {:.2}, at ({x:.3}, {y:.3}, {z:.3}){sep}{way}{}{}",
        f.kind, m.body, m.meeting.a, m.but, f.advice
    )
}

#[cfg(test)]
mod tests;
