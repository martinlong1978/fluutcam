// SPDX-License-Identifier: MIT OR Apache-2.0

//! Whether the tool fits beside a path that the control offsets (`control`
//! compensation, #181).
//!
//! The control sees one move and the next. It puts the tool at its radius to
//! the side of each move, cuts two moves short where they meet in an inside
//! corner, and rolls the tool round an outside one. It does not look
//! further. So for every move:
//! - an inside arc is wider than the tool;
//! - something of the move is left after its two neighbours took their part,
//!   or the control stops, or turns back and cuts into the part;
//! - where the tool is on what is left, and in the roll round a corner, no
//!   other move of the pass is nearer to it than its radius, as in a neck.
//!
//! These are the places where the offset of the path loses more than the
//! ends of two moves at a corner. The first two hold for the leads as well,
//! which can be cut into short lines. How far a lead is from the path is
//! looked at where it is made (`crate::leads`).

use crate::leads::{ALLOW, drop_spacing};
use crate::path2::{seg_closest, seg_tangent, unit};
use crate::region::{Seg2, seg_distance};
use crate::strategy::places;
use fluut_geom::{Point2, Point3, UnitVec3, Vec2};
use fluut_model::Diagnostic;
use fluut_model::resolve::control_lead_min;
use fluut_path::{
    AxisPos, CompSide, FeedRef, Motion, MotionInfo, Pass, PassKind, PathError, Segment,
    ToolpathResult,
};
use std::f64::consts::PI;

/// The most places that the message lists.
const PLACES: usize = 3;
/// Distances that differ by less are the same, mm.
const SAME: f64 = 1e-6;
/// How far the two ends of a move can turn it when the program rounds them to
/// 0.0001 inch, the coarsest that posts write: this over its length, radians.
const ROUND: f64 = 0.0036;
/// Moves in one box of [`Moves`].
const BLOCK: usize = 32;

/// The moves of one pass, seen from above, with boxes round each
/// [`BLOCK`] of them.
struct Moves {
    segs: Vec<Seg2>,
    boxes: Vec<[f64; 4]>,
}

impl Moves {
    fn new(segs: Vec<Seg2>) -> Moves {
        let boxes = segs
            .chunks(BLOCK)
            .map(|c| {
                let none = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
                c.iter().fold(none, |b, s| {
                    // An arc is within its length of its ends.
                    let more = if s.is_line() { 0.0 } else { s.length() };
                    [
                        b[0].min(s.a.x().min(s.b.x()) - more),
                        b[1].min(s.a.y().min(s.b.y()) - more),
                        b[2].max(s.a.x().max(s.b.x()) + more),
                        b[3].max(s.a.y().max(s.b.y()) + more),
                    ]
                })
            })
            .collect();
        Moves { segs, boxes }
    }

    /// A move that is nearer to `q` than `by`.
    fn nearer(&self, q: Point2, by: f64) -> Option<&Seg2> {
        let off = |b: &[f64; 4]| {
            let x = (b[0] - q.x()).max(q.x() - b[2]).max(0.0);
            let y = (b[1] - q.y()).max(q.y() - b[3]).max(0.0);
            x * x + y * y >= by * by
        };
        (self.segs.chunks(BLOCK).zip(&self.boxes))
            .filter(|(_, b)| !off(b))
            .flat_map(|(c, _)| c)
            .find(|s| seg_distance(s, q) < by)
    }
}

/// The tool beside the moves of one pass.
struct Beside<'a> {
    /// The moves with the leads.
    all: &'a [Seg2],
    /// The moves without them.
    m: &'a Moves,
    /// The tool radius, to the left of the way; less than 0 to the right.
    r: f64,
    /// The tool may be nearer to a move than its radius by this.
    allow: f64,
    /// Spacing of the places looked at.
    step: f64,
}

impl<'a> Beside<'a> {
    fn new(all: &'a [Seg2], m: &'a Moves, side: CompSide, r: f64, tol: f64) -> Beside<'a> {
        Beside {
            all,
            m,
            r: if side == CompSide::Left { r } else { -r },
            allow: ALLOW * tol,
            step: drop_spacing(r, tol),
        }
    }

    fn normal(&self, s: &Seg2, t: f64) -> Vec2 {
        let d = seg_tangent(s, t);
        Vec2::new(-d.y(), d.x()) * self.r.signum()
    }

    /// Where a tool of radius `r` is at `t` of move `s`.
    fn tool(&self, s: &Seg2, t: f64, r: f64) -> Point2 {
        s.point_at(t) + self.normal(s, t) * r
    }

    /// Into how many parts a move is divided to look at it.
    fn places(&self, s: &Seg2) -> usize {
        (s.length() / self.step).ceil().clamp(8.0, 1e6) as usize
    }

    /// The part of move `k` of [`Beside::all`] that its neighbours leave, or
    /// the place on the path where nothing is left or an arc is too small.
    fn left(&self, k: usize) -> Result<[f64; 2], Point2> {
        // A little more than the tool, since the program rounds its numbers.
        self.left_by(k, control_lead_min(self.r.abs()))
    }

    /// As [`Beside::left`], for a tool of radius `r`.
    fn left_by(&self, k: usize, r: f64) -> Result<[f64; 2], Point2> {
        let segs = self.all;
        let s = &segs[k];
        if let Some(g) = s.arc()
            && (g.sweep > 0.0) == (self.r > 0.0)
            && g.radius < r - SAME
        {
            return Err(s.point_at(0.5));
        }
        let cuts = |o: Option<&Seg2>, t: f64| {
            o.is_some_and(|o| seg_distance(o, self.tool(s, t, r)) < r - SAME)
        };
        let before = k.checked_sub(1).map(|j| &segs[j]);
        let after = segs.get(k + 1);
        let n = self.places(s);
        let at = |j: usize| j as f64 / n as f64;
        // The start that the move before takes, and the end that the next one
        // takes. The tolerance has no part in it: a control stops at a move
        // that turns back, however little.
        let mut lo = 0.0;
        if let Some(j) = (0..=n).rev().find(|&j| cuts(before, at(j))) {
            if j == n || (0..j).any(|i| !cuts(before, at(i))) {
                return Err(s.point_at(if j == n { 0.5 } else { at(j) }));
            }
            lo = border(at(j), at(j + 1), |t| cuts(before, t));
        }
        let mut hi = 1.0;
        if let Some(j) = (0..=n).find(|&j| cuts(after, at(j))) {
            if j == 0 || (j..=n).any(|i| !cuts(after, at(i))) {
                return Err(s.point_at(if j == 0 { 0.5 } else { at(j) }));
            }
            hi = border(at(j), at(j - 1), |t| cuts(after, t));
        }
        // Rounding turns a short move, and a corner that is straight becomes
        // an inside one. That takes more of the move at each such end.
        let off = ROUND / s.length();
        let inside = |a: Vec2, b: Vec2| libm::atan2(a.perp_dot(b), a.dot(b)) * self.r.signum();
        let ends = [
            before.map(|b| inside(seg_tangent(b, 1.0), seg_tangent(s, 0.0))),
            after.map(|a| inside(seg_tangent(s, 1.0), seg_tangent(a, 0.0))),
        ];
        let turned = ends.iter().flatten().filter(|t| **t > -off).count();
        let beside = match s.arc() {
            Some(g) if (g.sweep > 0.0) == (self.r > 0.0) => 1.0 - self.r.abs() / g.radius,
            _ => 1.0,
        };
        let rest = (hi - lo) * beside * s.length();
        if lo >= hi || rest <= 0.5 * turned as f64 * off * r {
            return Err(s.point_at(0.5 * (lo + hi)));
        }
        Ok([lo, hi])
    }

    /// How far the tool turns round the corner between two moves, if it is an
    /// outside one.
    fn roll(&self, s: &Seg2, next: &Seg2) -> Option<f64> {
        let (u, v) = (self.normal(s, 1.0), self.normal(next, 0.0));
        let turn = libm::atan2(u.perp_dot(v), u.dot(v));
        // Straight back is an outside corner on either side.
        if turn.abs() > PI - 1e-9 {
            return Some(-PI * self.r.signum());
        }
        (turn * self.r < 0.0).then_some(turn)
    }

    /// Where the tool, on what is left of move `k` of [`Beside::m`] or in
    /// the roll round the corner after it, is too near to another move: a
    /// place on the path.
    fn too_near(&self, k: usize, [lo, hi]: [f64; 2]) -> Option<Point2> {
        let s = &self.m.segs[k];
        let n = self.places(s);
        let mid = (0..=n)
            .map(|j| j as f64 / n as f64)
            .filter(|t| *t > lo && *t < hi);
        let hit = |q: Point2| self.m.nearer(q, self.r.abs() - self.allow);
        for t in std::iter::once(lo).chain(mid).chain([hi]) {
            if let Some(o) = hit(self.tool(s, t, self.r.abs())) {
                return Some(o.point_at(seg_closest(o, self.tool(s, t, self.r.abs()))));
            }
        }
        // The roll round an outside corner.
        let next = self.m.segs.get(k + 1)?;
        let u = self.normal(s, 1.0);
        if let Some(turn) = self.roll(s, next) {
            let n = (turn.abs() * self.r.abs() / self.step).ceil().max(1.0) as usize;
            for j in 1..n {
                let (sin, cos) = libm::sincos(turn * j as f64 / n as f64);
                let w = Vec2::new(u.x() * cos - u.y() * sin, u.x() * sin + u.y() * cos);
                if hit(s.b + unit(w) * self.r.abs()).is_some() {
                    return Some(s.b);
                }
            }
        }
        None
    }
}

/// Where `is` changes between `yes`, for which it holds, and `no`.
fn border(mut yes: f64, mut no: f64, is: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..40 {
        let mid = 0.5 * (yes + no);
        if is(mid) {
            yes = mid;
        } else {
            no = mid;
        }
    }
    no
}

/// A move seen from above, or none if it goes straight up or down.
fn flat(s: &Segment, out: &mut Vec<Seg2>) {
    let (Some(a), Some(b)) = (s.start(), s.end()) else {
        return;
    };
    let (a, b) = (
        Point2::new(a.xyz.x(), a.xyz.y()),
        Point2::new(b.xyz.x(), b.xyz.y()),
    );
    let (centre, sweep) = match s {
        Segment::Arc {
            centre,
            normal,
            sweep,
            ..
        }
        | Segment::Helix {
            centre,
            normal,
            sweep,
            ..
        } => (
            Point2::new(centre.x(), centre.y()),
            sweep * normal.get().z().signum(),
        ),
        _ => {
            if a.distance(b) > 1e-9 {
                out.push(Seg2 { a, b, bulge: 0.0 });
            }
            return;
        }
    };
    // Up to a half circle for each piece.
    let n = (sweep.abs() / PI - 1e-9).ceil().max(1.0) as usize;
    let mut from = a;
    for k in 1..=n {
        let to = if k == n {
            b
        } else {
            let (sin, cos) = libm::sincos(sweep * k as f64 / n as f64);
            let v = a - centre;
            centre + Vec2::new(v.x() * cos - v.y() * sin, v.x() * sin + v.y() * cos)
        };
        out.push(Seg2 {
            a: from,
            b: to,
            bulge: libm::tan(sweep / n as f64 / 4.0),
        });
        from = to;
    }
}

/// The moves of one pass with its leads, between G41 or G42 and G40.
#[derive(Clone, Default)]
struct Run {
    segs: Vec<Seg2>,
    /// The segment of the toolpath that each move is of.
    of: Vec<usize>,
    /// The higher end of each move.
    z: Vec<f64>,
    /// Where the moves that are not leads begin and end.
    cut: [usize; 2],
}

/// The passes that the control moves aside, each with the side.
fn runs(passes: &[Pass]) -> Vec<(CompSide, Run)> {
    let mut out: Vec<(CompSide, Run)> = Vec::new();
    let mut side = None;
    let mut i = 0;
    for p in passes {
        for s in &p.segments {
            i += 1;
            let m = s.motion().map(|m| m.motion);
            let now = match m {
                Some(Motion::LeadIn | Motion::Cut | Motion::LeadOut) => p.comp,
                _ => None,
            };
            if let Some(c) = now {
                if now != side {
                    out.push((c, Run::default()));
                }
                let run = &mut out.last_mut().expect("just pushed").1;
                flat(s, &mut run.segs);
                let ends = s.start().into_iter().chain(s.end());
                let z = ends.map(|e| e.xyz.z()).fold(f64::NEG_INFINITY, f64::max);
                run.z.resize(run.segs.len(), z);
                run.of.resize(run.segs.len(), i - 1);
                match m {
                    Some(Motion::LeadIn) => run.cut = [run.segs.len(); 2],
                    Some(Motion::Cut) => run.cut[1] = run.segs.len(),
                    _ => {}
                }
            }
            side = now;
        }
    }
    out.retain(|(_, r)| r.cut[0] < r.cut[1]);
    out
}

/// How the tool comes back to the programmed path after the lead-out. The
/// program takes it up beside the path, ends the compensation (G40) and goes
/// across at that height (#198).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Back {
    /// At the depth of the lead-out, as a rapid move: more than the program
    /// does, for checks that the tool keeps clear, also of a control that goes
    /// back sooner.
    Low,
    /// As the program does, for the stock that is left.
    High,
}

/// The way of the tool centre of a toolpath that the control moves aside.
#[derive(Clone, Debug)]
pub struct Moved {
    /// The passes are those of the toolpath, one for one.
    pub result: ToolpathResult,
    /// The segment of the toolpath, counted through its passes, that each
    /// segment of `result` is of. It never goes down.
    pub of: Vec<usize>,
}

/// The segments of [`Moved`] as they are made.
struct Way {
    passes: Vec<Pass>,
    of: Vec<usize>,
    /// Where the tool is.
    at: Option<AxisPos>,
}

impl Way {
    fn push(&mut self, s: Segment, i: usize) {
        self.at = s.end().copied().or(self.at);
        self.of.push(i);
        let pass = self.passes.last_mut().expect("a pass");
        pass.segments.push(s);
    }

    /// A straight move to `b`, unless the tool is there.
    fn line(&mut self, b: AxisPos, m: MotionInfo, i: usize) {
        if let Some(a) = self.at.filter(|a| !a.same_bits(&b)) {
            self.push(Segment::Line { a, b, m }, i);
        }
    }

    /// An arc about `centre` to `b`, level or with its height changing.
    fn arc(&mut self, b: AxisPos, centre: Point2, sweep: f64, m: MotionInfo, i: usize) {
        let Some(a) = self.at else { return };
        let centre = Point3::new(centre.x(), centre.y(), a.xyz.z());
        let normal = UnitVec3::Z;
        self.push(
            if a.xyz.z() == b.xyz.z() {
                Segment::Arc {
                    a,
                    b,
                    centre,
                    normal,
                    sweep,
                    m,
                }
            } else {
                Segment::Helix {
                    a,
                    b,
                    centre,
                    normal,
                    sweep,
                    m,
                }
            },
            i,
        );
    }
}

/// `p` over another place.
fn over(p: &AxisPos, q: Point2) -> AxisPos {
    AxisPos {
        xyz: Point3::new(q.x(), q.y(), p.xyz.z()),
        ..*p
    }
}

/// Where the centre of the tool of radius `r` goes when the control moves it
/// to the side of `result` (#197), for a path that [`check`] lets through:
/// - on the first move of the lead-in, from the programmed start to the side
///   of the path;
/// - beside each further move, cut short at inside corners and rolled round
///   outside ones;
/// - after the lead-out, `back` to the programmed path.
///
/// Heights and angles stay those of the programmed moves. The program that is
/// posted keeps the path as it is.
///
/// # Errors
/// The moves do not make a path, which is a fault of this function.
pub fn moved(result: &ToolpathResult, r: f64, tol: f64, back: Back) -> Result<Moved, PathError> {
    let runs = runs(result.passes());
    let none = Moves::new(Vec::new());
    let mut next = runs.iter().peekable();
    let mut way = Way {
        passes: Vec::new(),
        of: Vec::new(),
        at: None,
    };
    // The run that the tool is in, and the first of its moves still to do.
    let mut now: Option<(&(CompSide, Run), usize)> = None;
    let mut i = 0;
    for p in result.passes() {
        way.passes.push(Pass {
            segments: Vec::with_capacity(p.segments.len()),
            ..p.clone()
        });
        for s in &p.segments {
            if let Some(run) = next.next_if(|(_, r)| r.of[0] == i) {
                now = Some((run, 0));
            }
            match &mut now {
                Some((run, k)) => {
                    beside_segment(&mut way, s, i, run, k, &none, [r, tol]);
                    if *k == run.1.segs.len() {
                        now = None;
                        if back == Back::Low
                            && let (Some(end), Some(m)) = (s.end(), s.motion())
                        {
                            let m = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, m.tol);
                            way.line(*end, m, i);
                        }
                    }
                }
                None => along(&mut way, s, i),
            }
            i += 1;
        }
    }
    Ok(Moved {
        result: ToolpathResult::new(way.passes)?,
        of: way.of,
    })
}

/// Segment `i`, `s`, where the control does not move the tool aside. A tool
/// that is still beside the path goes up there, and then across.
fn along(way: &mut Way, s: &Segment, i: usize) {
    let aside = match (way.at, s.start()) {
        (Some(at), Some(a)) if !at.same_bits(a) => Some((at, *a)),
        _ => None,
    };
    match (aside, s) {
        (None, _) => way.push(s.clone(), i),
        (Some((at, _)), Segment::Line { a, b, m }) => {
            let up = (a.xyz.x(), a.xyz.y()) == (b.xyz.x(), b.xyz.y());
            let to = Point2::new(at.xyz.x(), at.xyz.y());
            if up {
                way.line(over(b, to), *m, i);
            }
            let m = if up {
                MotionInfo::new(Motion::Rapid, FeedRef::Rapid, m.tol)
            } else {
                *m
            };
            way.line(*b, m, i);
        }
        (Some((_, a)), _) => {
            if let Some(m) = s.motion() {
                way.line(a, *m, i);
            }
            way.push(s.clone(), i);
        }
    }
}

/// Segment `i`, `s`, of a run of moves that the control moves aside, of which
/// `k` is the first move still to do.
fn beside_segment(
    way: &mut Way,
    s: &Segment,
    i: usize,
    (side, run): &(CompSide, Run),
    k: &mut usize,
    none: &Moves,
    [r, tol]: [f64; 2],
) {
    let (Some(a), Some(b), Some(m)) = (s.start(), s.end(), s.motion().copied()) else {
        way.push(s.clone(), i);
        return;
    };
    let n = run.of[*k..].iter().take_while(|o| **o == i).count();
    if n == 0 {
        // Straight up or down, where the tool is.
        let at = way.at.unwrap_or(*a).xyz;
        way.line(over(b, Point2::new(at.x(), at.y())), m, i);
        return;
    }
    let beside = Beside::new(&run.segs, none, *side, r, tol);
    let left = |k: usize| beside.left_by(k, r).unwrap_or([0.0, 1.0]);
    if way.at.is_none() {
        way.at = Some(*a);
    }
    for j in 0..n {
        let (seg, next) = (&run.segs[*k], run.segs.get(*k + 1));
        let after = next.map(|o| (o, left(*k + 1)[0]));
        let height = |t: f64| {
            let (z0, z1) = (a.xyz.z(), b.xyz.z());
            let t = (j as f64 + t) / n as f64;
            if t == 1.0 { z1 } else { z0 + (z1 - z0) * t }
        };
        let to = |t: f64, h: f64| {
            let q = beside.tool(seg, t, r);
            AxisPos {
                xyz: Point3::new(q.x(), q.y(), height(h)),
                ..if j + 1 == n && h == 1.0 { *b } else { *a }
            }
        };
        if *k == 0 {
            // The tool goes aside on this move.
            let end = match after {
                Some((o, lo)) if lo > 0.0 => {
                    let q = beside.tool(o, lo, r);
                    over(&to(1.0, 1.0), q)
                }
                _ => to(1.0, 1.0),
            };
            way.line(end, m, i);
        } else {
            let [lo, hi] = left(*k);
            let (from, end) = (to(lo, 0.0), to(hi, 1.0));
            // An inside arc as wide as the tool leaves it where it is.
            match seg.arc().filter(|g| {
                let c = Point2::new(from.xyz.x(), from.xyz.y());
                c.distance(g.centre) > 1e-6
            }) {
                Some(g) => {
                    way.line(from, m, i);
                    way.arc(end, g.centre, g.sweep * (hi - lo), m, i);
                }
                None => way.line(end, m, i),
            }
        }
        // Round an outside corner.
        if let (Some((o, _)), Some(at)) = (after, way.at)
            && let Some(turn) = beside.roll(seg, o)
        {
            let q = beside.tool(o, 0.0, r);
            if q.distance(Point2::new(at.xyz.x(), at.xyz.y())) > 1e-6 {
                way.arc(over(&at, q), seg.b, turn, m, i);
            }
        }
        *k += 1;
    }
}

/// What the tool of radius `r` cuts for sure where the control moves it to
/// the side of the cuts of `result` (#193), for the stock that is left: the
/// cuts, moved aside, without the ends that inside corners take. The leads,
/// the plunges and the way round outside corners are left out, so what they
/// cut counts as there. A cut that slopes counts at its higher end.
pub fn surely_cut(result: &ToolpathResult, r: f64, tol: f64) -> Result<ToolpathResult, PathError> {
    let rapid = MotionInfo::new(Motion::Rapid, FeedRef::Rapid, tol as f32);
    let cut = MotionInfo::new(Motion::Cut, FeedRef::Cut, tol as f32);
    let mut segments: Vec<Segment> = Vec::new();
    for (side, run) in runs(result.passes()) {
        let m = Moves::new(Vec::new());
        let b = Beside::new(&run.segs, &m, side, r, tol);
        for k in run.cut[0]..run.cut[1] {
            let Ok([lo, hi]) = b.left(k) else { continue };
            let s = &run.segs[k];
            let at = |t: f64| {
                let q = b.tool(s, t, r);
                AxisPos::xyz(Point3::new(q.x(), q.y(), run.z[k]))
            };
            let (from, to) = (at(lo), at(hi));
            if from.xyz.distance(to.xyz) < 1e-6 {
                continue;
            }
            if let Some(last) = segments.last().and_then(Segment::end).copied()
                && last != from
            {
                segments.push(Segment::Line {
                    a: last,
                    b: from,
                    m: rapid,
                });
            }
            segments.push(match s.arc() {
                None => Segment::Line {
                    a: from,
                    b: to,
                    m: cut,
                },
                Some(g) => Segment::Arc {
                    a: from,
                    b: to,
                    centre: Point3::new(g.centre.x(), g.centre.y(), run.z[k]),
                    normal: UnitVec3::Z,
                    sweep: g.sweep * (hi - lo),
                    m: cut,
                },
            });
        }
    }
    ToolpathResult::new(vec![Pass {
        kind: PassKind::Cut,
        segments,
        comp: None,
    }])
}

/// The error for `passes`, whose cuts the control moves aside by the tool
/// radius `r`, where the tool does not fit. These are the moves as they are
/// posted: a tab or the longest move can make short ones.
pub fn check(passes: &[Pass], r: f64, tol: f64, step: &dyn Fn()) -> Option<Diagnostic> {
    let mut found: Vec<Point3> = Vec::new();
    let mut seen: Vec<(CompSide, Run)> = Vec::new();
    for (side, run) in runs(passes) {
        // The levels of a contour are the same way.
        let same = |o: &(CompSide, Run)| o.0 == side && o.1.cut == run.cut && o.1.segs == run.segs;
        if seen.iter().any(same) {
            continue;
        }
        let m = Moves::new(run.segs[run.cut[0]..run.cut[1]].to_vec());
        let b = Beside::new(&run.segs, &m, side, r, tol);
        let mut add = |p: Point2| {
            let p = Point3::new(p.x(), p.y(), run.z[run.cut[1] - 1]);
            if found.len() < PLACES && found.iter().all(|q| (*q - p).length() > 4.0 * r) {
                found.push(p);
            }
        };
        // Moves with nothing left first: they are where the fault is, and
        // the moves beside them come too near to something as well.
        // The control moves the tool aside on the first move of the lead-in,
        // so the tool is not beside that one yet.
        let first = usize::from(run.cut[0] > 0);
        let left: Vec<_> = (first..run.segs.len())
            .map(|k| {
                if k % 256 == 0 {
                    step();
                }
                b.left(k).map_err(&mut add).ok()
            })
            .collect();
        let cut = left[run.cut[0] - first..run.cut[1] - first].iter();
        for (k, left) in cut.enumerate() {
            if k % 256 == 0 {
                step();
            }
            if let Some(p) = (*left).and_then(|l| b.too_near(k, l)) {
                add(p);
            }
        }
        seen.push((side, run));
    }
    (!found.is_empty()).then(|| {
        Diagnostic::error(
            "cam.contour_2d.compensation.fit",
            format!(
                "with `control` compensation the tool of radius {r} mm does not fit beside the \
                 path at {}: the control would stop there or cut into the part. Use a smaller \
                 tool or the compensation `computer`",
                places(&found)
            ),
        )
        .at("passes.compensation")
    })
}
