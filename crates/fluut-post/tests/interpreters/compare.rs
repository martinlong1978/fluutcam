// SPDX-License-Identifier: MIT OR Apache-2.0

//! Does the interpreter's way of the tool equal the toolpath's?
//!
//! Every cut must follow the toolpath, from its start to its end, in order
//! and within [`TOL`], in the state the toolpath means; there is no other
//! cut. Rapids must reach the toolpath's rapid points in order. A rapid the
//! program adds (to a tool change, to turn the axis) may only go straight up,
//! or stay at or above the clearance height. Where nobody knows where the
//! tool is (at the start, after a tool change and after a stop), the first
//! rapid goes along Z alone (#170).

use super::expected::{Item, Want};
use super::trace::{Event, Feed, Pos, State};
use fluut_path::{CycleKind, CycleParams};

/// How far, in mm (and degrees of A), a point of the program may be from the
/// toolpath. Above the rounding of an inch program (0.0013 mm) and Grbl's
/// arc tolerance (0.002 mm), and below any mistake worth the name.
pub const TOL: f64 = 0.008;

#[derive(Copy, Clone, Debug)]
pub struct Rules {
    /// Added rapids stay at or above this height.
    pub clear_z: f64,
    /// A rapid turns the axis only at or above this height.
    pub turn_z: f64,
    /// The controller reports the tool it holds.
    pub tools: bool,
    /// A change of tool must stop the program.
    pub pause_at_change: bool,
    /// The tool length offset in force while each tool cuts.
    pub tlo: fn(u32) -> f64,
    /// Optional stops are written as stops.
    pub optional_as_stop: bool,
}

fn dist(a: Pos, b: Pos) -> f64 {
    (0..4)
        .map(|k| (a[k] - b[k]) * (a[k] - b[k]))
        .sum::<f64>()
        .sqrt()
}

fn show(p: Pos) -> String {
    format!("X{:.4} Y{:.4} Z{:.4} A{:.4}", p[0], p[1], p[2], p[3])
}

/// Where `p` lies on the segment from `a` to `b`: how far off it, and how far
/// along, 0 to 1.
fn project(p: Pos, a: Pos, b: Pos) -> (f64, f64) {
    let d: Pos = std::array::from_fn(|k| b[k] - a[k]);
    let l2: f64 = d.iter().map(|v| v * v).sum();
    let t = if l2 > 0.0 {
        ((0..4).map(|k| (p[k] - a[k]) * d[k]).sum::<f64>() / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q: Pos = std::array::from_fn(|k| a[k] + d[k] * t);
    (dist(p, q), t)
}

/// A way being followed: how far along it the program is, in mm.
struct Follow<'a> {
    path: &'a [Pos],
    /// The way from the start to each point.
    along: Vec<f64>,
    done: f64,
}

impl<'a> Follow<'a> {
    fn new(path: &'a [Pos]) -> Follow<'a> {
        let mut along = vec![0.0];
        for w in path.windows(2) {
            along.push(along[along.len() - 1] + dist(w[0], w[1]));
        }
        Follow {
            path,
            along,
            done: 0.0,
        }
    }

    fn finished(&self) -> bool {
        self.along[self.along.len() - 1] - self.done <= TOL
    }

    /// Goes to `p`, a step of at most `step` from where the program was: the
    /// nearest point of the way ahead, no further than the step allows.
    fn reach(&mut self, p: Pos, step: f64) -> Result<(), String> {
        let limit = self.done + step * 1.05 + 4.0 * TOL;
        let mut best: Option<(f64, f64)> = None;
        for (i, w) in self.path.windows(2).enumerate() {
            let (a0, a1) = (self.along[i], self.along[i + 1]);
            if a1 < self.done - TOL || a0 > limit {
                continue;
            }
            let (off, t) = project(p, w[0], w[1]);
            let s = a0 + (a1 - a0) * t;
            if s <= limit && best.is_none_or(|(o, _)| off < o) {
                best = Some((off, s));
            }
        }
        let Some((_, s)) = best.filter(|(o, s)| *o <= TOL && *s >= self.done - TOL) else {
            return Err(format!(
                "{} is off the toolpath by {:.4} (at {:.3} of {:.3} mm along the move from {} to {})",
                show(p),
                best.map_or(f64::INFINITY, |b| b.0),
                self.done,
                self.along[self.along.len() - 1],
                show(self.path[0]),
                show(self.path[self.path.len() - 1]),
            ));
        };
        self.done = self.done.max(s);
        Ok(())
    }

    /// Follows one move of the program, point by point.
    fn follow(&mut self, path: &[Pos]) -> Result<(), String> {
        for w in path.windows(2) {
            let n = ((dist(w[0], w[1]) / 0.1).ceil() as usize).max(1);
            let step = dist(w[0], w[1]) / n as f64;
            for k in 1..=n {
                let f = k as f64 / n as f64;
                let p: Pos = std::array::from_fn(|i| w[0][i] + (w[1][i] - w[0][i]) * f);
                self.reach(p, step)?;
            }
        }
        Ok(())
    }
}

struct Checker<'a> {
    events: &'a [Event],
    next: usize,
    /// Where the program has the tool; `None` before its first move.
    at: Option<Pos>,
    /// Where the toolpath has it.
    path_at: Option<Pos>,
    rules: Rules,
    /// A stop with the spindle and coolant off since the last cut.
    stopped: bool,
    /// A hole left the tool higher than its R plane (G98).
    high: bool,
    /// The tool changed, and nothing has cut with the new one yet.
    changed: bool,
    /// The tool may be anywhere: on the stock, beside a clamp (#170).
    lost: bool,
    /// The tool the controller held at the last rapid.
    held: u32,
}

fn check_state(state: &State, want: Want, rules: &Rules) -> Result<(), String> {
    let mut wrong = Vec::new();
    if state.spindle != 1 {
        wrong.push(format!(
            "the spindle is not turning clockwise ({})",
            state.spindle
        ));
    }
    if (state.rpm - want.rpm).abs() > 0.5 {
        wrong.push(format!("S is {} and not {}", state.rpm, want.rpm));
    }
    if (state.flood, state.mist) != (want.flood, want.mist) {
        wrong.push(format!(
            "coolant is flood {} mist {} and not flood {} mist {}",
            state.flood, state.mist, want.flood, want.mist
        ));
    }
    if state.offset != want.offset {
        wrong.push(format!(
            "work offset {} and not {}",
            state.offset, want.offset
        ));
    }
    if rules.tools && state.tool != want.tool {
        wrong.push(format!("tool {} and not {}", state.tool, want.tool));
    }
    let tlo = (rules.tlo)(want.tool);
    if (state.tlo - tlo).abs() > TOL {
        wrong.push(format!("tool length offset {} and not {tlo}", state.tlo));
    }
    if wrong.is_empty() {
        Ok(())
    } else {
        Err(wrong.join("; "))
    }
}

fn check_feed(got: Feed, path: &[Pos], want: f64, radius: f64) -> Result<(), String> {
    match got {
        Feed::PerMin(f) => {
            if radius > 0.0 {
                return Err(format!("a rotary cut at {f} mm/min, not in inverse time"));
            }
            if (f - want).abs() > 0.2 + want * 0.001 {
                return Err(format!("F is {f} mm/min and not {want}"));
            }
        }
        Feed::Minutes(m) => {
            let (a, b) = (path[0], path[path.len() - 1]);
            let turn = (b[3] - a[3]) * radius * std::f64::consts::PI / 180.0;
            let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2], turn];
            let length = d.iter().map(|v| v * v).sum::<f64>().sqrt();
            let time = length / want;
            if (m - time).abs() > time * 0.005 {
                return Err(format!("the line takes {m} min and not {time}"));
            }
        }
    }
    Ok(())
}

impl<'a> Checker<'a> {
    fn peek(&self) -> Option<&'a Event> {
        self.events.get(self.next)
    }

    /// The first rapid of a tool that may be anywhere goes along Z alone.
    fn first_rapid(&mut self, path: &[Pos], state: &State) -> Result<(), String> {
        let (from, to) = (path[0], path[path.len() - 1]);
        self.lost |= state.tool != self.held;
        self.held = state.tool;
        if std::mem::take(&mut self.lost) && dist(from, [to[0], to[1], from[2], to[3]]) > TOL {
            return Err(format!(
                "the first rapid of a tool that may stand beside a clamp goes across: {} to {}",
                show(from),
                show(to)
            ));
        }
        Ok(())
    }

    /// May the program add this rapid, which the toolpath has not?
    fn added_rapid(&self, from: Pos, to: Pos) -> Result<(), String> {
        let turns = (to[3] - from[3]).abs() > TOL;
        let up = (to[0] - from[0]).abs() <= TOL
            && (to[1] - from[1]).abs() <= TOL
            && to[2] >= from[2] - TOL
            && !turns;
        let low = from[2].min(to[2]);
        if turns && low < self.rules.turn_z - TOL {
            return Err(format!(
                "a rapid turns the axis below the clearance height: {} to {}",
                show(from),
                show(to)
            ));
        }
        // After a cycle that returned high (G98): straight down again to
        // where the toolpath has the tool, above the hole it has made.
        let back = self.high
            && self.path_at.is_some_and(|p| dist(p, to) <= TOL)
            && dist(from, [to[0], to[1], from[2], to[3]]) <= TOL;
        if !up && !back && low < self.rules.clear_z - TOL {
            return Err(format!(
                "a rapid that the toolpath has not: {} to {}",
                show(from),
                show(to)
            ));
        }
        Ok(())
    }

    fn note_stop(&mut self, state: &State) {
        self.lost = true;
        if state.spindle == 0 && !state.flood && !state.mist {
            self.stopped = true;
        }
    }

    /// Passes over what moves nothing and the rapids the program may add.
    /// Stops at a cut.
    fn pass_over(&mut self) -> Result<(), String> {
        while let Some(e) = self.peek() {
            match e {
                Event::Move {
                    path,
                    feed: None,
                    state,
                } => {
                    self.first_rapid(path, state)?;
                    let to = path[path.len() - 1];
                    if let Some(from) = self.at {
                        self.added_rapid(from, to)?;
                    }
                    self.at = Some(to);
                }
                Event::Move { .. } | Event::RigidTap { .. } => return Ok(()),
                Event::Stop { state, .. } => self.note_stop(state),
                Event::Dwell(_) | Event::End { .. } => {}
            }
            self.next += 1;
        }
        Ok(())
    }

    /// Before the first cut with a new tool, the program must have stopped.
    fn check_change(&mut self) -> Result<(), String> {
        if std::mem::take(&mut self.changed) && self.rules.pause_at_change && !self.stopped {
            return Err("the tool changes without a stop with the spindle off".into());
        }
        Ok(())
    }

    fn rapid(&mut self, to: Pos) -> Result<(), String> {
        loop {
            match self.peek() {
                Some(Event::Move {
                    path,
                    feed: None,
                    state,
                }) => {
                    self.first_rapid(path, state)?;
                    let end = path[path.len() - 1];
                    let from = self.at;
                    self.next += 1;
                    self.at = Some(end);
                    let arrived = dist(end, to) <= TOL;
                    // The toolpath's own rapid, from where it has the tool.
                    let own = arrived
                        && match (from, self.path_at) {
                            (Some(f), Some(p)) => dist(f, p) <= TOL,
                            _ => false,
                        };
                    if let Some(from) = from.filter(|_| !own) {
                        self.added_rapid(from, end)?;
                    }
                    if arrived {
                        break;
                    }
                }
                Some(Event::Stop { state, .. }) => {
                    self.note_stop(state);
                    self.next += 1;
                }
                Some(Event::Dwell(_)) => self.next += 1,
                _ => {
                    // Already there: nothing to move.
                    if self.at.is_some_and(|at| dist(at, to) <= TOL) {
                        break;
                    }
                    return Err(format!(
                        "no rapid to {}; the tool is at {}",
                        show(to),
                        self.at.map_or_else(|| "?".into(), show)
                    ));
                }
            }
        }
        self.path_at = Some(to);
        self.high = false;
        Ok(())
    }

    fn cut(&mut self, path: &[Pos], feed: f64, radius: f64, want: Want) -> Result<(), String> {
        let mut follow = Follow::new(path);
        self.pass_over()?;
        self.check_change()?;
        while !follow.finished() {
            match self.peek() {
                Some(Event::Move {
                    path: got,
                    feed: Some(f),
                    state,
                }) => {
                    let start = self.at.unwrap_or(got[0]);
                    let mut way = got.clone();
                    way[0] = start;
                    if follow.done == 0.0 && dist(start, path[0]) > TOL {
                        return Err(format!(
                            "a cut starts at {} and not at {}",
                            show(start),
                            show(path[0])
                        ));
                    }
                    follow.follow(&way)?;
                    check_state(state, want, &self.rules)?;
                    check_feed(*f, &way, feed, radius)?;
                    self.at = Some(way[way.len() - 1]);
                    self.next += 1;
                }
                Some(Event::Dwell(_) | Event::Stop { .. }) => self.next += 1,
                other => {
                    return Err(format!(
                        "the cut from {} to {} stops after {:.3} mm: {other:?}",
                        show(path[0]),
                        show(path[path.len() - 1]),
                        follow.done
                    ));
                }
            }
        }
        self.path_at = Some(path[path.len() - 1]);
        self.stopped = false;
        Ok(())
    }

    /// A hole, however the controller makes it: straight down the hole's
    /// axis, never a rapid into stock not yet cut, never below the bottom,
    /// pecks no deeper than asked, and out again to the R plane or above.
    fn hole(&mut self, at: Pos, c: &CycleParams, feed: f64, want: Want) -> Result<(), String> {
        let tap = c.kind == CycleKind::Tap;
        let bottom = c.depth_z;
        // As deep as the stock is cut.
        let mut cut_to = c.top_z;
        let mut retracted = true;
        let mut pecks = 0;
        let mut dwelt = false;
        let mut reversed_up = false;
        self.pass_over()?;
        self.check_change()?;
        let here = self.at.ok_or("a hole before any move")?;
        if dist(here, [at[0], at[1], here[2], at[3]]) > TOL || here[2] < c.retract_z - TOL {
            return Err(format!("a hole at {} starts from {}", show(at), show(here)));
        }
        loop {
            let z = self.at.map_or(0.0, |p| p[2]);
            if cut_to <= bottom + TOL && z >= c.retract_z - TOL {
                break;
            }
            let on_axis = |p: Pos| dist(p, [at[0], at[1], p[2], at[3]]) <= TOL;
            match self.peek() {
                Some(Event::Move {
                    path,
                    feed: f,
                    state,
                }) => {
                    let to = path[path.len() - 1];
                    if !on_axis(to) {
                        return Err(format!(
                            "a move leaves the hole at {} for {} before it is done (depth {cut_to})",
                            show(at),
                            show(to)
                        ));
                    }
                    if to[2] < bottom - TOL {
                        return Err(format!("the hole goes to {} below {bottom}", to[2]));
                    }
                    if let Some(f) = f {
                        let spindle = state.spindle;
                        let mut s = *state;
                        if tap && to[2] > z {
                            reversed_up = spindle == -1;
                            s.spindle = 1;
                        }
                        check_state(&s, want, &self.rules)?;
                        check_feed(*f, &[[at[0], at[1], z, at[3]], to], feed, 0.0)?;
                        if to[2] < z {
                            if z < cut_to - TOL {
                                return Err(format!("a feed starts below the hole, at {z}"));
                            }
                            if to[2] < cut_to - TOL {
                                if let Some(q) = c.peck
                                    && cut_to - to[2] > q + TOL
                                {
                                    return Err(format!("a peck of {} mm", cut_to - to[2]));
                                }
                                if c.kind == CycleKind::Peck && pecks > 0 && !retracted {
                                    return Err("a peck without a full retract before it".into());
                                }
                                cut_to = to[2];
                                pecks += 1;
                                retracted = false;
                            }
                        }
                    } else if to[2] < cut_to - TOL {
                        return Err(format!(
                            "a rapid to {} into stock that is cut to {cut_to}",
                            to[2]
                        ));
                    }
                    if to[2] >= c.retract_z - TOL {
                        retracted = true;
                    }
                    self.at = Some(to);
                }
                Some(Event::RigidTap {
                    from,
                    bottom: b,
                    state,
                }) if tap => {
                    if !on_axis(*from) || !on_axis(*b) || (b[2] - bottom).abs() > TOL {
                        return Err(format!("a rigid tap to {} and not {bottom}", show(*b)));
                    }
                    check_state(state, want, &self.rules)?;
                    cut_to = bottom;
                    pecks += 1;
                    reversed_up = true;
                }
                Some(Event::Dwell(s)) => {
                    if (cut_to - bottom).abs() <= TOL
                        && c.dwell_s.is_some_and(|d| (d - s).abs() < 1e-3)
                    {
                        dwelt = true;
                    } else if c.dwell_s.is_some() && *s > 0.0 {
                        return Err(format!("a dwell of {s} s at depth {cut_to}"));
                    }
                }
                other => {
                    return Err(format!(
                        "the hole at {} is not done (depth {cut_to} of {bottom}): {other:?}",
                        show(at)
                    ));
                }
            }
            self.next += 1;
        }
        if c.dwell_s.is_some_and(|d| d > 0.0) && !dwelt {
            return Err("the hole has no dwell".into());
        }
        if let Some(q) = c.peck {
            let least = ((c.top_z - bottom) / q - 1e-9).ceil() as usize;
            if pecks < least {
                return Err(format!("{pecks} pecks and not {least}"));
            }
        }
        if tap && !reversed_up {
            return Err("the tap comes out without the spindle turning back".into());
        }
        self.path_at = Some([at[0], at[1], c.retract_z, at[3]]);
        // A cycle may leave the tool higher than the R plane (G98).
        self.high = self.at.is_some_and(|p| p[2] > c.retract_z + TOL);
        self.stopped = false;
        Ok(())
    }

    fn item(&mut self, item: &Item) -> Result<(), String> {
        match item {
            // Checked at the first cut with the new tool: the rapids to it
            // are the next items' own.
            Item::ToolChange => {
                self.changed = true;
                Ok(())
            }
            Item::Rapid { to } => self.rapid(*to),
            Item::Cut {
                path,
                feed,
                radius,
                want,
            } => self.cut(path, *feed, *radius, *want),
            Item::Hole {
                at,
                cycle,
                feed,
                want,
            } => self.hole(*at, cycle, *feed, *want),
            Item::Dwell(s) => self.until(
                |e| matches!(e, Event::Dwell(d) if (d - s).abs() < 1e-3),
                &format!("dwell of {s} s"),
            ),
            Item::Stop { optional } => {
                let optional = *optional && !self.rules.optional_as_stop;
                self.until(
                    |e| matches!(e, Event::Stop { optional: o, .. } if *o == optional),
                    &format!("stop (optional {optional})"),
                )
            }
        }
    }

    /// Goes on to the event a manual NC item asks for, past nothing but the
    /// rapids the program may add.
    fn until(&mut self, wanted: impl Fn(&Event) -> bool, what: &str) -> Result<(), String> {
        loop {
            let event = self.peek();
            if let Some(Event::Stop { state, .. }) = event {
                self.note_stop(state);
            }
            match event {
                Some(e) if wanted(e) => {
                    self.next += 1;
                    return Ok(());
                }
                Some(Event::Move {
                    path,
                    feed: None,
                    state,
                }) => {
                    self.first_rapid(path, state)?;
                    let to = path[path.len() - 1];
                    if let Some(from) = self.at {
                        self.added_rapid(from, to)?;
                    }
                    self.at = Some(to);
                    self.next += 1;
                }
                other => return Err(format!("no {what}: {other:?}")),
            }
        }
    }

    /// Nothing cuts after the toolpath, and the program ends with the spindle
    /// and coolant off.
    fn end(&mut self) -> Result<(), String> {
        self.pass_over()?;
        match self.peek() {
            Some(e) => Err(format!("a cut after the end of the toolpath: {e:?}")),
            None => match self
                .events
                .iter()
                .rev()
                .find(|e| matches!(e, Event::End { .. }))
            {
                Some(Event::End { state }) if state.spindle == 0 && !state.flood && !state.mist => {
                    Ok(())
                }
                other => Err(format!("the program ends with something on: {other:?}")),
            },
        }
    }
}

/// Checks the way of one file against its items.
pub fn compare(items: &[Item], events: &[Event], rules: Rules) -> Result<(), String> {
    let mut c = Checker {
        events,
        next: 0,
        at: None,
        path_at: None,
        rules,
        stopped: false,
        high: false,
        changed: false,
        lost: true,
        held: 0,
    };
    for (i, item) in items.iter().enumerate() {
        c.item(item)
            .map_err(|e| format!("item {i} of {}, event {}: {e}", items.len(), c.next))?;
    }
    c.end().map_err(|e| format!("at the end: {e}"))
}
