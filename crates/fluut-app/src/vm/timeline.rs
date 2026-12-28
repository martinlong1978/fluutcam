// SPDX-License-Identifier: MIT OR Apache-2.0

//! The program timeline (S 08 §8.7, D13 §7): the whole program as clips,
//! Setups as groups and toolpaths as clips as wide as their estimated
//! time, with markers, totals and the playhead.
//!
//! Nothing here estimates a time. A clip has the times of its Setup's
//! simulation where there is one, else the time estimates of the snapshot
//! (D11 §6), which are the ones the simulation plays. Nor is there a
//! second playhead: where the Setup is simulated it is [`Playback`], which
//! the Simulation tab and the ribbon move too ([`Scrub`]).
//!
//! A [`Program`] is built once per snapshot and a [`Layout`] once per
//! width; a frame only looks up the clips in view.

use super::playback::{Playback, clock};
use super::ribbon::{Stage, current_setup};
use super::tree::RowStatus;
use super::{Selection, fmt_num};
use crate::session::Snapshot;
use crate::text::{data, tr, tr_args};
use fluut_model::project::{DisplayUnit, SetupKind, plan_id};
use fluut_model::{FieldKind, ToolpathTypeId};
use std::collections::BTreeMap;
use std::ops::Range;

/// The smallest width of a clip, points: room for its status mark.
pub const MIN_CLIP: f32 = 22.0;
/// The width of a Setup with no toolpaths: room for a name.
pub const EMPTY_GROUP: f32 = 72.0;
/// The width of a toolpath with no time, where there is room: for a name.
pub const NO_TIME: f32 = 96.0;
/// The space between Setups.
pub const GROUP_GAP: f32 = 6.0;
/// When the smallest clips alone fill the view, the strip is this much
/// wider than they need, so a long toolpath still looks longer.
const STRETCH: f32 = 1.5;

/// Whether the strip shows.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Strip {
    /// The user's choice: the whole strip, or one line.
    pub open: bool,
    /// The window is too low for more than one line.
    pub low: bool,
}

impl Default for Strip {
    fn default() -> Self {
        Strip {
            open: true,
            low: false,
        }
    }
}

impl Strip {
    /// The whole strip shows, not only its line.
    pub fn full(self) -> bool {
        self.open && !self.low
    }
}

/// A toolpath on the strip, or one tool of a toolpath with several.
#[derive(Clone, PartialEq, Debug)]
pub struct Clip {
    /// Its id; `t1~2` for the second tool of `t1`.
    pub toolpath: String,
    pub name: String,
    /// Toolpath type.
    pub detail: String,
    /// The name of its tool; empty for a toolpath with none.
    pub tool: String,
    /// As the Browser shows it, when it is not being calculated.
    pub status: RowStatus,
    /// Index into [`Program::groups`].
    pub group: usize,
    /// Times in its Setup, s, as in the Setup's simulation. Equal when it
    /// has no time: not calculated, disabled, or no motion.
    pub start: f64,
    pub end: f64,
    /// Its length with the unit; empty with no result.
    pub length: String,
}

/// A Setup on the strip.
#[derive(Clone, PartialEq, Debug)]
pub struct Group {
    pub setup: String,
    /// Name, index angle and time.
    pub label: String,
    /// Indices into [`Program::clips`].
    pub clips: Range<usize>,
    /// Program time at its start, s.
    pub start: f64,
    pub duration: f64,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MarkerKind {
    /// Another tool than the toolpath before.
    Tool,
    /// The rotary axis turns to the Setup's index angle.
    Index,
    /// The machine clamps the rotary axis after an index move.
    Clamp,
    /// It lets the axis go again, for a rotary Setup.
    Unclamp,
}

/// Something that happens before a clip starts.
#[derive(Clone, PartialEq, Debug)]
pub struct Marker {
    pub kind: MarkerKind,
    pub clip: usize,
    pub text: String,
}

/// A place in the program: a clip and the time in its Setup, s.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Spot {
    pub clip: usize,
    pub t: f64,
}

/// The program as the strip shows it.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Program {
    pub groups: Vec<Group>,
    /// Every toolpath, or its tools, in machining order.
    pub clips: Vec<Clip>,
    /// In clip order; those of one clip in the order they happen.
    pub markers: Vec<Marker>,
    /// Estimated time of every toolpath with a current result, s.
    pub duration: f64,
    /// Enabled toolpaths that have no time yet, so the totals lack them.
    pub missing: usize,
    /// The total time and length, as shown.
    pub total: String,
    pub length: String,
    /// What the totals are made of.
    pub totals_tip: String,
    /// Clip index by toolpath id: of one with several tools the first too.
    index: BTreeMap<String, usize>,
}

/// A time that lacks `missing` toolpaths.
fn time_text(secs: f64, missing: usize) -> String {
    match missing {
        0 => clock(secs),
        _ if secs <= 0.0 => tr("timeline-no-time"),
        _ => tr_args("timeline-at-least", &[("value", &clock(secs))]),
    }
}

/// A length to the nearest mm, or a tenth of an inch.
fn length_text(mm: f64, unit: DisplayUnit) -> String {
    let (symbol, scale) = super::inspector::display(FieldKind::Length, unit);
    let v = mm / scale;
    let v = match unit {
        DisplayUnit::Mm => v.round(),
        DisplayUnit::Inch => (v * 10.0).round() / 10.0,
    };
    format!("{} {}", fmt_num(v), symbol.unwrap_or_default())
}

impl Program {
    pub fn new(s: &Snapshot) -> Program {
        let mut p = Program::default();
        let resolved = fluut_model::setup::resolve_all(&s.project);
        let (mut cut, mut rapid) = (0.0, 0.0);
        // What the machine was left with: for the markers.
        let mut tool: Option<u32> = None;
        let mut angle: Option<f64> = None;
        let mut clamped = false;
        for (gi, (st, rs)) in s.project.setups.iter().zip(&resolved).enumerate() {
            let first = p.clips.len();
            let sim = s.sims.get(&st.id);
            let mut played = sim.map_or(&[][..], |v| &v.clips).iter().peekable();
            let (mut t, mut missing) = (0.0, 0);
            let kind = rs.as_ref().ok().map(|r| r.kind);
            let index = rs
                .as_ref()
                .ok()
                .filter(|r| r.kind == SetupKind::Indexed)
                .map(|r| r.index_angle);
            // The last toolpath found without a time.
            let mut lacks = "";
            for tp in s.runs(&st.id) {
                let i = p.clips.len();
                if i == first {
                    if let Some(a) = index {
                        if angle != Some(a) {
                            let text = tr_args("timeline-marker-index", &[("angle", &fmt_num(a))]);
                            p.mark(MarkerKind::Index, i, text);
                            if s.rotary_clamp {
                                p.mark(MarkerKind::Clamp, i, tr("timeline-marker-clamp"));
                                clamped = true;
                            }
                        }
                        angle = Some(a);
                    } else if kind == Some(SetupKind::Rotary) {
                        if std::mem::take(&mut clamped) {
                            p.mark(MarkerKind::Unclamp, i, tr("timeline-marker-unclamp"));
                        }
                        angle = None;
                    }
                }
                let cutter = s.tools.get(tp.tool_ref());
                let tool_name = cutter
                    .map(|c| data(if c.name.is_empty() { &c.id } else { &c.name }))
                    .unwrap_or_default();
                let moves = tp.kind() != ToolpathTypeId::ManualNc;
                if let Some(n) = cutter.map(|c| c.number)
                    && tp.is_enabled()
                    && moves
                {
                    if tool.is_some_and(|b| b != n) {
                        let text = tr_args("timeline-marker-tool", &[("tool", &tool_name)]);
                        p.mark(MarkerKind::Tool, i, text);
                    }
                    tool = Some(n);
                }
                // The simulation's own times, else the estimates it uses.
                let (start, end) = if let Some(c) = played.next_if(|c| c.toolpath == tp.id) {
                    (c.start, c.end)
                } else if sim.is_some() {
                    (t, t)
                } else {
                    let d = s.times.get(&tp.id).copied();
                    let of = plan_id(&tp.id);
                    if d.is_none() && tp.is_enabled() && moves && lacks != of {
                        // One with several tools counts once.
                        missing += 1;
                        lacks = of;
                    }
                    (t, t + d.unwrap_or(0.0))
                };
                t = end;
                let stats = s.stats.get(&tp.id);
                if let Some(x) = stats {
                    cut += x.cut_length;
                    rapid += x.rapid_length;
                }
                p.index.insert(tp.id.clone(), i);
                p.index.entry(plan_id(&tp.id).to_owned()).or_insert(i);
                p.clips.push(Clip {
                    toolpath: tp.id.clone(),
                    name: data(&tp.name),
                    detail: tr(&format!("toolpath-type-{}", tp.kind().as_str())),
                    tool: tool_name,
                    status: RowStatus::of(s.status(&tp.id)),
                    group: gi,
                    start,
                    end,
                    length: stats.map_or_else(String::new, |x| {
                        length_text(x.cut_length + x.rapid_length, s.project.units)
                    }),
                });
            }
            let duration = sim.map_or(t, |v| v.duration);
            let time = time_text(duration, missing);
            let name = data(&st.name);
            let label = match index {
                Some(a) => {
                    let args = [("name", &*name), ("angle", &fmt_num(a)), ("time", &time)];
                    tr_args("timeline-setup-indexed", &args)
                }
                None => tr_args("timeline-setup", &[("name", &name), ("time", &time)]),
            };
            p.groups.push(Group {
                setup: st.id.clone(),
                label,
                clips: first..p.clips.len(),
                start: p.duration,
                duration,
            });
            p.duration += duration;
            p.missing += missing;
        }
        let unit = s.project.units;
        p.total = time_text(p.duration, p.missing);
        p.length = match (length_text(cut + rapid, unit), p.missing) {
            _ if cut + rapid <= 0.0 => String::new(),
            (all, 0) => all,
            (some, _) => tr_args("timeline-at-least", &[("value", &some)]),
        };
        p.totals_tip = tr_args("timeline-total-time", &[("time", &clock(p.duration))]);
        let lengths = [
            ("cut", &*length_text(cut, unit)),
            ("rapid", &length_text(rapid, unit)),
        ];
        p.totals_tip.push('\n');
        p.totals_tip
            .push_str(&tr_args("timeline-total-length", &lengths));
        if p.missing > 0 {
            p.totals_tip.push('\n');
            let n = p.missing.to_string();
            p.totals_tip
                .push_str(&tr_args("timeline-missing", &[("count", &n)]));
        }
        p
    }

    fn mark(&mut self, kind: MarkerKind, clip: usize, text: String) {
        self.markers.push(Marker { kind, clip, text });
    }

    pub fn clip_of(&self, toolpath: &str) -> Option<usize> {
        self.index.get(toolpath).copied()
    }

    pub fn group_of(&self, setup: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.setup == setup)
    }

    /// The markers of the clips `clips`.
    pub fn markers_of(&self, clips: &Range<usize>) -> &[Marker] {
        let at = |i: usize| self.markers.partition_point(|m| m.clip < i);
        &self.markers[at(clips.start)..at(clips.end)]
    }

    /// The place of time `t` of a Setup: the toolpath that runs then, at
    /// the end of the Setup its last one.
    fn at_time(&self, g: &Group, t: f64) -> Option<Spot> {
        let clips = &self.clips[g.clips.clone()];
        let i = clips.partition_point(|c| c.end <= t);
        let i = if i < clips.len() {
            i
        } else {
            // Past the end: the last toolpath that takes time.
            clips
                .iter()
                .rposition(|c| c.end > c.start)
                .or_else(|| clips.len().checked_sub(1))?
        };
        Some(Spot {
            clip: g.clips.start + i,
            t,
        })
    }

    /// `now / total` in program time, or the total alone.
    pub fn time_text(&self, at: Option<Spot>) -> String {
        let Some(at) = at.filter(|_| self.duration > 0.0) else {
            return self.total.clone();
        };
        let now = self.groups[self.clips[at.clip].group].start + at.t;
        tr_args("sim-time", &[("now", &clock(now)), ("total", &self.total)])
    }

    /// What hovering clip `i` says: its whole name, type and tool, its
    /// state in the Browser's words, its time and length.
    pub fn tooltip(&self, i: usize, status: RowStatus) -> String {
        let c = &self.clips[i];
        let mut out = c.name.clone();
        let mut line = |s: &str| {
            if !s.is_empty() {
                out.push('\n');
                out.push_str(s);
            }
        };
        line(&c.detail);
        line(&c.tool);
        line(&status.text());
        if c.end > c.start {
            line(&tr_args(
                "timeline-clip-time",
                &[("time", &clock(c.end - c.start)), ("length", &c.length)],
            ));
        }
        out
    }
}

/// Where the groups and clips are, in points from the left of the strip's
/// content: `[left, right]` each.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Layout {
    /// The whole content; more than the view when it has to scroll.
    pub width: f32,
    pub clips: Vec<[f32; 2]>,
    pub groups: Vec<[f32; 2]>,
}

impl Layout {
    /// Fits the program to a view `view` points wide: each clip as wide as
    /// its share of the time, but at least [`MIN_CLIP`]. Those with no time
    /// are [`NO_TIME`] wide, less when they would take over half the view;
    /// with no times at all they share it.
    pub fn new(p: &Program, view: f32) -> Layout {
        let n = p.clips.len();
        let empty = p.groups.iter().filter(|g| g.clips.is_empty()).count();
        let fixed =
            empty as f32 * EMPTY_GROUP + p.groups.len().saturating_sub(1) as f32 * GROUP_GAP;
        let least = n as f32 * MIN_CLIP;
        // The width the clips share.
        let mut room = (view - fixed).max(0.0);
        if room < least {
            room = least * STRETCH;
        }
        // Points per second: the shortest clips are MIN_CLIP wide, the
        // others share what is left.
        let untimed = p.clips.iter().filter(|c| c.end <= c.start).count();
        let unknown = if untimed == n {
            room / n.max(1) as f32
        } else {
            (room / (2 * untimed.max(1)) as f32).min(NO_TIME)
        }
        .max(MIN_CLIP);
        room -= untimed as f32 * unknown;
        let mut d: Vec<f64> = p.clips.iter().map(|c| c.end - c.start).collect();
        d.retain(|d| *d > 0.0);
        d.sort_by(f64::total_cmp);
        let mut time: f64 = d.iter().sum();
        let mut left = f64::from(room);
        let mut scale = 0.0;
        for x in d {
            if time <= 0.0 {
                break;
            }
            scale = left / time;
            if x * scale >= f64::from(MIN_CLIP) {
                break;
            }
            left -= f64::from(MIN_CLIP);
            time -= x;
        }
        let mut l = Layout::default();
        let mut x = 0.0;
        for g in &p.groups {
            if !l.groups.is_empty() {
                x += GROUP_GAP;
            }
            let start = x;
            for c in &p.clips[g.clips.clone()] {
                let w = if c.end > c.start {
                    (((c.end - c.start) * scale) as f32).max(MIN_CLIP)
                } else {
                    unknown
                };
                let right = x + w;
                l.clips.push([x, right]);
                x = right;
            }
            if g.clips.is_empty() {
                x += EMPTY_GROUP;
            }
            l.groups.push([start, x]);
        }
        l.width = x;
        l
    }

    /// The clips that show between `from` and `to`.
    pub fn visible(&self, from: f32, to: f32) -> Range<usize> {
        let a = self.clips.partition_point(|c| c[1] <= from);
        let b = self.clips.partition_point(|c| c[0] < to);
        a..b.max(a)
    }

    /// The place at `x`: beyond the ends, the first or last.
    pub fn hit(&self, p: &Program, x: f32) -> Option<Spot> {
        let last = self.clips.len().checked_sub(1)?;
        let clip = self.clips.partition_point(|c| c[1] <= x).min(last);
        let ([l, r], c) = (self.clips[clip], &p.clips[clip]);
        let f = f64::from(((x - l) / (r - l)).clamp(0.0, 1.0));
        Some(Spot {
            clip,
            t: c.start + f * (c.end - c.start),
        })
    }

    /// Where `at` is. A clip with no time has its left edge.
    pub fn x_of(&self, p: &Program, at: Spot) -> f32 {
        let ([l, r], c) = (self.clips[at.clip], &p.clips[at.clip]);
        if c.end <= c.start {
            return l;
        }
        let f = ((at.t - c.start) / (c.end - c.start)).clamp(0.0, 1.0);
        l + f as f32 * (r - l)
    }
}

/// Where the playhead was put while its Setup had no simulation.
#[derive(Clone, PartialEq, Debug)]
pub struct At {
    pub toolpath: String,
    pub t: f64,
}

/// What scrubbing reads and changes.
#[derive(Clone, PartialEq, Debug)]
pub struct Scrub {
    pub stage: Stage,
    pub selection: Selection,
    pub playback: Playback,
    pub at: Option<At>,
}

impl Scrub {
    /// Puts the playhead at `to`. A simulated Setup's simulation goes
    /// there and the Simulate stage opens, so that it is seen (#214); the
    /// selection then stays, or moves to the Setup scrubbed into. Where
    /// nothing is simulated, the stage stays and the toolpath under the
    /// playhead is selected, which highlights it. It starts no job.
    pub fn to(&mut self, p: &Program, s: &Snapshot, to: Spot) {
        let clip = &p.clips[to.clip];
        let setup = &p.groups[clip.group].setup;
        let sim = s.sims.get(setup);
        if let Some(v) = sim {
            if self.playback.setup.as_ref() != Some(setup) || self.playback.duration != v.duration {
                self.playback.reset(setup, v.duration);
                // The stock shown may be another Setup's.
                self.playback.sent = None;
            }
            self.playback.seek(to.t, v.duration);
            self.stage = Stage::Simulate;
        }
        self.at = Some(At {
            toolpath: clip.toolpath.clone(),
            t: to.t,
        });
        if sim.is_none() {
            self.selection = match s.setup_of_inlay(&clip.toolpath) {
                Some(on) => Selection::Setup(on.to_owned()),
                None => Selection::Toolpath(plan_id(&clip.toolpath).to_owned()),
            };
        } else if current_setup(s, &self.selection).as_ref() != Some(setup) {
            self.selection = Selection::Setup(setup.clone());
        }
    }

    /// Where the playhead is: in the Setup the viewport shows.
    pub fn playhead(&self, p: &Program, s: &Snapshot) -> Option<Spot> {
        playhead(p, s, &self.selection, &self.playback, self.at.as_ref())
    }
}

/// Where the playhead is, in the Setup that the viewport shows: at the
/// simulation's time; with no simulation, where it was put, or else at the
/// start of the selected toolpath or of the Setup.
pub fn playhead(
    p: &Program,
    s: &Snapshot,
    selection: &Selection,
    playback: &Playback,
    at: Option<&At>,
) -> Option<Spot> {
    let setup = current_setup(s, selection)?;
    let g = p.group_of(&setup)?;
    if let Some(v) = s.sims.get(&setup) {
        let same = playback.setup.as_ref() == Some(&setup) && playback.duration == v.duration;
        return p.at_time(g, if same { playback.t } else { v.duration });
    }
    let start = |clip: usize| Spot {
        clip,
        t: p.clips[clip].start,
    };
    let put = at.and_then(|a| {
        let clip = p.clip_of(&a.toolpath)?;
        let c = &p.clips[clip];
        let t = a.t.clamp(c.start, c.end);
        g.clips.contains(&clip).then_some(Spot { clip, t })
    });
    match selection {
        Selection::Toolpath(id) => {
            let clip = p.clip_of(id)?;
            let on = |x: &Spot| plan_id(&p.clips[x.clip].toolpath) == id;
            Some(put.filter(on).unwrap_or(start(clip)))
        }
        _ => put.or_else(|| (!g.clips.is_empty()).then(|| start(g.clips.start))),
    }
}

#[cfg(test)]
mod tests;
