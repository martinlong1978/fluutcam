// SPDX-License-Identifier: MIT OR Apache-2.0

//! The places a program goes to against the travel of the machine (#163,
//! D08 §7).
//!
//! **What is known.** `travel` limits the spindle gauge line in machine
//! coordinates (spec 02 §2.3). A program gives the tool tip in work
//! coordinates, and the tip hangs below the gauge line by what the tool
//! sticks out: more than nothing, and at most its overall length and holder.
//! Where the work zero stands in the machine is not known, except for Y and
//! Z of a rotary or indexed Setup, whose zero lies on the rotary axis: each
//! of them is known where the machine gives it in the `centre` of the axis
//! (#215). Where it does not, they are checked as in any other Setup, and
//! nothing here takes a value for them.
//!
//! **What is an error.** Only what no place of the work zero can put right:
//! heights of one tool in one Setup, which has one zero, that are further
//! apart than the travel (X and Y of all its tools, which no length moves);
//! and, about the rotary axis, a place that is outside the travel whatever
//! the tool sticks out.
//!
//! **What is a warning.** A height that the whole length of the tool takes
//! past the travel, and, with the zero not known, moves of one work offset
//! that take most of the travel: more than [`MOST_Z`] of it in Z, where a
//! zero is rarely far from an end, and more than [`MOST_XY`] in X and Y. And
//! an axis for which the machine has no travel (#179), or a turning axis that
//! is not continuous and has no limits (#199), since nothing is checked there.

use super::Session;
use fluut_cam::control::Back;
use fluut_geom::Vec3;
use fluut_model::Diagnostic;
use fluut_model::machine::{Machine, ToolChangeStyle, TouchPlate};
use fluut_model::params::ToolpathTypeId;
use fluut_model::setup::resolve_all;
use fluut_path::Segment;
use fluut_post::Approach;
use std::collections::BTreeMap;

/// The share of a travel above which the place of the work zero is worth a
/// warning.
const MOST_Z: f64 = 0.5;
const MOST_XY: f64 = 0.9;
/// Slack for the rounding of the arithmetic, mm.
const SLACK: f64 = 1e-6;

/// What the post writes of its own.
pub(super) struct PostMoves {
    /// The post has no `G53`: its safe retracts go to the highest safe Z in
    /// work coordinates.
    pub no_g53: bool,
    /// Machine X and Y where the post parks with `G53`.
    pub park: Option<[f64; 2]>,
}

/// The lowest and highest of some values, and what each belongs to.
#[derive(Clone, Default)]
struct Span(Option<(f64, String, f64, String)>);

impl Span {
    fn add(&mut self, v: f64, at: &str) {
        match &mut self.0 {
            None => self.0 = Some((v, at.to_owned(), v, at.to_owned())),
            Some((lo, lo_at, hi, hi_at)) => {
                if v < *lo {
                    (*lo, *lo_at) = (v, at.to_owned());
                }
                if v > *hi {
                    (*hi, *hi_at) = (v, at.to_owned());
                }
            }
        }
    }

    fn join(&mut self, o: &Span) {
        if let Some((lo, lo_at, hi, hi_at)) = &o.0 {
            self.add(*lo, lo_at);
            self.add(*hi, hi_at);
        }
    }
}

/// The Z of one tool in one Setup.
#[derive(Default)]
struct ToolZ {
    /// The overall length and holder; `None` when the tool has no length.
    length: Option<f64>,
    /// Every Z the program goes to with it.
    all: Span,
    /// The same without the turn heights, which `setup.clearance.index_travel`
    /// checks about the axis.
    moves: Span,
}

struct SetupPlaces {
    name: String,
    offset: String,
    /// The zero lies on the rotary axis: machine Y and Z of it, each where
    /// the machine gives it. `None` for a Setup that does not turn.
    axis: Option<[Option<f64>; 2]>,
    x: Span,
    y: Span,
    z: BTreeMap<String, ToolZ>,
    /// The first toolpath, which carries the warnings.
    first: String,
}

/// A finding, with the toolpath that carries it when it is a warning.
pub(super) type Found = (String, Diagnostic);

const LETTERS: [&str; 3] = ["X", "Y", "Z"];

/// Where the position of a rotary axis comes from, for a message about it:
/// it is the machine's, and not in the program (#215).
pub(super) fn given_by(machine: &str) -> String {
    format!("the field Centre in the definition of machine `{machine}`")
}

/// The name of `m` in messages.
pub(super) fn machine_name(m: &Machine) -> &str {
    if m.fields.name.is_empty() {
        &m.id
    } else {
        &m.fields.name
    }
}

impl Session {
    /// The places of a program of the Setups in `chosen` against the travel
    /// of machine `m`. `turns` and `approaches` are by Setup in project
    /// order, as the post gets them.
    pub(super) fn travel_notes(
        &self,
        m: &Machine,
        chosen: &dyn Fn(&str) -> bool,
        turns: &[Option<f64>],
        approaches: &[Option<Approach>],
        post: &PostMoves,
    ) -> Vec<Found> {
        let t = &m.fields.travel;
        let travel = [t.x, t.y, t.z];
        let name = machine_name(m);
        let mut out = Vec::new();
        let (setups, parks) = self.places(m, chosen, turns, approaches, post, &mut out);
        // An axis with no travel is compared with nothing (#179).
        let without: Vec<&str> = (0..3)
            .filter(|i| travel[*i].is_none())
            .map(|i| LETTERS[i])
            .collect();
        if let (Some((last, before)), Some(s)) = (without.split_last(), setups.first()) {
            let axes = match before {
                [] => (*last).to_owned(),
                _ => format!("{} and {last}", before.join(", ")),
            };
            out.push((
                s.first.clone(),
                Diagnostic::warning(
                    "setup.travel.missing",
                    format!(
                        "machine `{name}` has no travel for {axes}: FluutCAM does not check \
                         whether the program goes beyond the end of the axis there, so the machine \
                         can run into its end stop. Enter the travel in the machine definition"
                    ),
                ),
            ));
        }
        // Nor does an axis that is said to have an end, but not where (#199).
        if let (Some(a), Some(s)) = (m.turning_axis(), setups.iter().find(|s| s.axis.is_some()))
            && !a.continuous
            && a.limits_deg.len() != 2
        {
            out.push((
                s.first.clone(),
                Diagnostic::warning(
                    "setup.travel.limits_missing",
                    format!(
                        "axis {} of machine `{name}` is not continuous and has no limits: FluutCAM \
                         does not check whether the program turns it past its end stop. Enter the \
                         limits of the axis in the machine definition, or make it continuous if it \
                         turns without end",
                        a.name
                    ),
                ),
            ));
        }
        // Each Setup by itself: one zero for all of it.
        let mut failed = [false; 3];
        for s in &setups {
            for (i, span) in [&s.x, &s.y].into_iter().enumerate() {
                let (Some([min, max]), Some((lo, lo_at, hi, hi_at))) = (travel[i], &span.0) else {
                    continue;
                };
                if hi - lo > max - min + SLACK {
                    failed[i] = true;
                    out.push((
                        s.first.clone(),
                        Diagnostic::error(
                            "setup.travel.span",
                            format!(
                                "Setup `{}` goes from {l} {lo:.3} ({lo_at}) to {l} {hi:.3} ({hi_at}), \
                                 {:.3} mm, and the {l} travel of machine `{name}` is {:.3} mm (machine \
                                 {l} {min:.3} to {max:.3}): no place of the work zero holds both. Cut a \
                                 narrower area or lay the part the other way, or post for a machine with \
                                 more {l} travel",
                                s.name,
                                hi - lo,
                                max - min,
                                l = LETTERS[i],
                            ),
                        ),
                    ));
                }
            }
            let Some([min, max]) = travel[2] else {
                continue;
            };
            for (tool, z) in &s.z {
                let Some((lo, lo_at, hi, hi_at)) = &z.all.0 else {
                    continue;
                };
                if hi - lo > max - min + SLACK {
                    failed[2] = true;
                    out.push((
                        s.first.clone(),
                        Diagnostic::error(
                            "setup.travel.span",
                            format!(
                                "Setup `{}`: tool `{tool}` goes from Z {lo:.3} ({lo_at}) to Z {hi:.3} \
                                 ({hi_at}), {:.3} mm, and the Z travel of machine `{name}` is {:.3} mm \
                                 (machine Z {min:.3} to {max:.3}): no place of the work zero holds both. \
                                 Bring the heights nearer (clearance height, safety distance, depth) or \
                                 post for a machine with more Z travel",
                                s.name,
                                hi - lo,
                                max - min,
                            ),
                        ),
                    ));
                }
            }
        }
        // About the rotary axis the place of the zero is known, in Y and in
        // Z, where the machine gives it.
        let given = given_by(name);
        for s in &setups {
            let Some([cy, cz]) = s.axis else { continue };
            if let (Some(cy), Some([min, max]), Some((lo, lo_at, hi, hi_at))) =
                (cy, travel[1], &s.y.0)
            {
                for (y, at) in [(lo, lo_at), (hi, hi_at)] {
                    let to = cy + y;
                    if to < min - SLACK || to > max + SLACK {
                        failed[1] = true;
                        out.push((
                            s.first.clone(),
                            Diagnostic::error(
                                "setup.travel.outside",
                                format!(
                                    "Setup `{}` goes to Y {y:.3} ({at}) from the rotary axis, which \
                                     stands at machine Y {cy:.3} ({given}): that is machine Y {to:.3}, \
                                     and the Y travel is {min:.3} to {max:.3}, so the spindle would \
                                     reach the end of its travel. Correct the field Centre if the axis \
                                     does not stand there, or cut a narrower area",
                                    s.name
                                ),
                            ),
                        ));
                        break;
                    }
                }
            }
            let (Some(cz), Some([min, max])) = (cz, travel[2]) else {
                continue;
            };
            for (tool, z) in &s.z {
                let Some((lo, lo_at, hi, hi_at)) = &z.moves.0 else {
                    continue;
                };
                let head = format!(
                    "Setup `{}`: the rotary axis stands at machine Z {cz:.3} ({given}), and the Z \
                     travel is {min:.3} to {max:.3}. Tool `{tool}`",
                    s.name
                );
                let mut error = |m: String| {
                    failed[2] = true;
                    let d = Diagnostic::error("setup.travel.outside", m);
                    out.push((s.first.clone(), d));
                };
                // The tip alone is above the travel.
                if cz + hi > max + SLACK {
                    error(format!(
                        "{head} goes to Z {hi:.3} above the axis ({hi_at}), machine Z {:.3} at the \
                         tip alone, so the spindle would reach the top of its travel. Lower the \
                         heights (clearance height, safety distance, stock size), or correct the \
                         field Centre if the axis does not stand there",
                        cz + hi
                    ));
                    continue;
                }
                // The gauge line is below the travel even with the tool out
                // by its whole length.
                if let Some(l) = z.length
                    && cz + lo + l < min - SLACK
                {
                    error(format!(
                        "{head} goes to Z {lo:.3} from the axis ({lo_at}), machine Z {:.3} for the \
                         spindle even with its whole length of {l:.3} mm, so the spindle would \
                         reach the bottom of its travel. Cut less deep, use a longer tool, or \
                         correct the field Centre if the axis does not stand there",
                        cz + lo + l
                    ));
                    continue;
                }
                let mut needs = Vec::new();
                if cz + lo < min - SLACK {
                    needs.push(format!(
                        "at Z {lo:.3} ({lo_at}) it must stick out at least {:.3} mm below the \
                         spindle, or the spindle reaches the bottom of its travel",
                        min - cz - lo
                    ));
                }
                if let Some(l) = z.length
                    && cz + hi + l > max + SLACK
                {
                    needs.push(format!(
                        "at Z {hi:.3} ({hi_at}) it may stick out at most {:.3} mm (its whole length \
                         is {l:.3} mm), or the spindle reaches the top of its travel",
                        max - cz - hi
                    ));
                }
                if !needs.is_empty() {
                    out.push((
                        s.first.clone(),
                        Diagnostic::warning(
                            "setup.travel.stickout",
                            format!(
                                "{head}: {}. Measure it at the machine before you run the program",
                                needs.join(", and ")
                            ),
                        ),
                    ));
                }
            }
        }
        // The moves of one work offset, with a zero that is not known.
        for i in 0..3 {
            let Some([min, max]) = travel[i] else {
                continue;
            };
            if failed[i] {
                continue;
            }
            // Whether it is in Y and Z of a Setup is up to its rotary axis; the
            // last value says that one of the Setups has its zero there.
            let mut offsets: BTreeMap<&str, (Span, Vec<&str>, &str, bool)> = BTreeMap::new();
            let known = |s: &SetupPlaces| i > 0 && s.axis.is_some_and(|a| a[i - 1].is_some());
            for s in setups.iter().filter(|s| !known(s)) {
                let e = offsets.entry(&s.offset).or_insert((
                    Span::default(),
                    Vec::new(),
                    &s.first,
                    false,
                ));
                e.3 |= i > 0 && s.axis.is_some();
                match i {
                    0 => e.0.join(&s.x),
                    1 => e.0.join(&s.y),
                    _ => s.z.values().for_each(|z| e.0.join(&z.all)),
                }
                e.1.push(&s.name);
            }
            let share = if i == 2 { MOST_Z } else { MOST_XY };
            for (offset, (span, names, first, on_axis)) in offsets {
                let Some((lo, _, hi, _)) = span.0 else {
                    continue;
                };
                if hi - lo <= share * (max - min) + SLACK {
                    continue;
                }
                let l = LETTERS[i];
                let names: Vec<String> = names.iter().map(|n| format!("`{n}`")).collect();
                let mut check = if hi - lo > max - min + SLACK {
                    "that is more than the travel, so it runs only if the work zero is set again \
                     between these Setups"
                        .to_owned()
                } else {
                    format!(
                        "check at the machine: with the {} at the work zero, machine {l} must read \
                         from {:.3} to {:.3}{}",
                        if i == 2 { "tool tip" } else { "spindle" },
                        min - lo,
                        max - hi,
                        if i == 2 { ", for each tool" } else { "" },
                    )
                };
                if on_axis {
                    check.push_str(
                    ". In a rotary or indexed Setup the work zero is on the rotary axis: measure \
                     where the axis stands and enter it in the machine definition (field Centre), \
                     and FluutCAM compares it with the travel itself",
                    );
                }
                out.push((
                    first.to_owned(),
                    Diagnostic::warning(
                        "setup.travel.zero",
                        format!(
                            "work offset {offset} (Setup {}): {l} goes from {lo:.3} to {hi:.3}, \
                             {:.3} mm of the {:.3} mm of {l} travel of machine `{name}`, and \
                             FluutCAM does not know where the work zero is; {check}",
                            names.join(", "),
                            hi - lo,
                            max - min,
                        ),
                    ),
                ));
            }
        }
        // The park position is in machine coordinates.
        if let (Some(park), Some(first)) = (post.park, parks) {
            for i in 0..2 {
                if let Some([min, max]) = travel[i]
                    && (park[i] < min - SLACK || park[i] > max + SLACK)
                {
                    out.push((
                        first.clone(),
                        Diagnostic::error(
                            "setup.travel.outside",
                            format!(
                                "the program goes to the park position at machine {l} {:.3}, and \
                                 the {l} travel of machine `{name}` is {min:.3} to {max:.3}. Set the \
                                 post's `park.position` in the machine definition",
                                park[i],
                                l = LETTERS[i],
                            ),
                        ),
                    ));
                }
            }
        }
        out
    }

    /// Where the program goes in each Setup, and the toolpath where it first
    /// parks, if it does. An index angle beyond the limits of the axis goes
    /// into `out`.
    fn places(
        &self,
        m: &Machine,
        chosen: &dyn Fn(&str) -> bool,
        turns: &[Option<f64>],
        approaches: &[Option<Approach>],
        post: &PostMoves,
        out: &mut Vec<Found>,
    ) -> (Vec<SetupPlaces>, Option<String>) {
        let axis = m.turning_axis();
        let divided = self.divided();
        let project = divided.project();
        let used: Vec<(usize, _)> = project
            .setups
            .iter()
            .zip(resolve_all(project))
            .enumerate()
            .filter_map(|(si, (s, r))| Some((si, (s, r.ok()?))))
            .filter(|(_, (s, _))| chosen(&s.id))
            .collect();
        let may_cut = |t: &&fluut_model::project::Toolpath| {
            t.is_enabled() && t.kind() != ToolpathTypeId::ManualNc
        };
        // A toolpath with nothing left to cut brings no tool into the program.
        let in_program = self.in_program();
        let cutting = |t: &&fluut_model::project::Toolpath| in_program(t);
        // A pause or a park is written only in these cases.
        let mut tools: Vec<&str> = used
            .iter()
            .flat_map(|(_, (s, _))| s.toolpaths.iter().filter(cutting))
            .map(|t| t.tool_ref())
            .collect();
        tools.dedup();
        let changer = &m.fields.tool_changer;
        let pauses = changer.style == ToolChangeStyle::Pause && tools.len() > 1;
        let parks = pauses || m.fields.park.at_end;
        let plate: Option<TouchPlate> = m
            .fields
            .touch_plate
            .filter(|_| pauses && changer.z_probe == fluut_model::machine::ZProbe::TouchPlate);
        // `[ZH]`: the highest safe Z of the program (spec 05 §5.6), where a
        // post without `G53` retracts to and a probing cycle comes back to.
        let over_top = approaches.contains(&Some(Approach::Top));
        // The retract before the program goes on in another work offset
        // (#180, #195).
        let other_offset = used
            .windows(2)
            .any(|w| w[0].1.1.work_offset != w[1].1.1.work_offset);
        let home =
            (plate.is_some() || (post.no_g53 && (parks || over_top || other_offset))).then(|| {
                used.iter()
                    .flat_map(|(si, (s, _))| {
                        let safe = s.toolpaths.iter().filter(may_cut).filter_map(|t| {
                            let r = self.result(&t.id)?;
                            r.segments().find_map(Segment::start).map(|a| a.xyz.z())
                        });
                        let over = match approaches.get(*si).copied().flatten() {
                            Some(Approach::Over(z)) => Some(z),
                            _ => None,
                        };
                        safe.chain(over)
                    })
                    .fold(0.0_f64, f64::max)
            });
        let length = |tool: &str| self.tools.get(tool).and_then(|t| t.gauge_length());
        let tool_name = |tool: &str| {
            self.tools
                .get(tool)
                .map_or_else(|| tool.to_owned(), |t| t.id.clone())
        };
        let mut setups = Vec::new();
        let mut first_park = None;
        let mut before: Option<&str> = None;
        for (si, (s, r)) in used.iter() {
            let name = if s.name.is_empty() { &s.id } else { &s.name };
            // A Setup that cuts nothing turns A all the same.
            let first = s.toolpaths.iter().find(may_cut);
            if let (fluut_model::project::SetupKind::Indexed, Some(a), Some(first)) =
                (r.kind, axis, first)
                && !a.continuous
                && let [min, max] = a.limits_deg[..]
            {
                let reversed = a.direction == fluut_model::machine::Direction::LeftHand;
                let deg = if reversed {
                    0.0 - r.index_angle
                } else {
                    r.index_angle
                };
                if deg < min - SLACK || deg > max + SLACK {
                    out.push((
                        first.id.clone(),
                        Diagnostic::error(
                            "setup.travel.angle",
                            format!(
                                "Setup `{name}` turns {} to {deg}°, beyond the limits of the axis, \
                                 {min}° to {max}°. Change the index angle of the Setup",
                                a.name
                            ),
                        ),
                    ));
                }
            }
            let Some(first) = first else { continue };
            let mut p = SetupPlaces {
                name: name.clone(),
                offset: r.work_offset.clone(),
                axis: axis
                    .filter(|_| r.kind.is_rotary())
                    .map(|a| [a.centre[1], a.centre[2]]),
                x: Span::default(),
                y: Span::default(),
                z: BTreeMap::new(),
                first: first.id.clone(),
            };
            let now = s.toolpaths.iter().find(cutting).map(|t| t.tool_ref());
            // The rise before A turns starts with the tool of the Setup
            // before still in the spindle, or with the program's first tool.
            // A rotary Setup rises again after a tool change (#170).
            if let Some(h) = turns
                .get(*si)
                .copied()
                .flatten()
                .filter(|_| r.kind.is_rotary())
            {
                let mut risen = vec![before.or(now)];
                if r.kind == fluut_model::project::SetupKind::Rotary {
                    risen.push(now);
                }
                for t in risen.into_iter().flatten() {
                    let z = p.z.entry(tool_name(t)).or_default();
                    z.length = length(t);
                    z.all.add(h, "the retract before A turns");
                }
            }
            // So does the way from the Setup before.
            let approach = approaches.get(*si).copied().flatten();
            if let (Some(prev), Some(Approach::Over(h))) = (before, approach) {
                for t in [Some(prev), now].into_iter().flatten() {
                    let z = p.z.entry(tool_name(t)).or_default();
                    z.length = length(t);
                    z.all
                        .add(h, "the way over the fixtures from the Setup before");
                    z.moves
                        .add(h, "the way over the fixtures from the Setup before");
                }
            }
            for t in s.toolpaths.iter().filter(cutting) {
                if parks && first_park.is_none() {
                    first_park = Some(t.id.clone());
                }
                before = Some(t.tool_ref());
                let Some(result) = self.result(&t.id) else {
                    continue;
                };
                // Where the control moves the tool aside, it goes farther
                // than the path (#197).
                let mut b = result.stats().bounds;
                if let Some(tool) = self.tools.get(t.tool_ref()) {
                    match crate::sim::moved(t, tool, &result, Back::Low) {
                        Ok(None) => {}
                        Ok(Some(way)) => b = way.result.stats().bounds,
                        // At most its radius.
                        Err(_) => {
                            let r = tool.radius();
                            b.min += Vec3::new(-r, -r, 0.0);
                            b.max += Vec3::new(r, r, 0.0);
                        }
                    }
                }
                let at = format!(
                    "toolpath `{}`",
                    if t.name.is_empty() { &t.id } else { &t.name }
                );
                let mut points = Vec::new();
                if !b.is_empty() {
                    points.extend([b.min, b.max].map(|p| [p.x(), p.y(), p.z()]));
                }
                let mut heights = Vec::new();
                for seg in result.segments() {
                    if let Segment::Cycle { cycle, .. } = seg {
                        heights.push(cycle.retract_z);
                    }
                }
                let z = p.z.entry(tool_name(t.tool_ref())).or_default();
                z.length = length(t.tool_ref());
                for q in points {
                    p.x.add(q[0], &at);
                    p.y.add(q[1], &at);
                    heights.push(q[2]);
                }
                for h in heights {
                    z.all.add(h, &at);
                    z.moves.add(h, &at);
                }
                if let Some(h) = home {
                    let at = "the retract to the highest safe Z of the program";
                    z.all.add(h, at);
                    z.moves.add(h, at);
                }
            }
            if let Some(plate) = plate {
                let at = "the touch plate";
                p.x.add(plate.position[0], at);
                p.y.add(plate.position[1], at);
            }
            setups.push(p);
        }
        (setups, first_park)
    }
}
