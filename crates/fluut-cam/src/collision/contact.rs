// SPDX-License-Identifier: MIT OR Apache-2.0

//! Contact with the stock, or entry into it (#248).
//!
//! The tool above its flutes is as wide as the cutter. Beside a wall that the
//! same cutter made at a higher level it touches the wall, and that is no
//! collision; only going into the stock is one. The top map ([`TopMap`])
//! cannot tell the two apart: a cell is cut only when all of it is, so a wall
//! seems to stand up to a cell further in than it does. [`Cuts`] gives a second
//! answer where the map says that there may be material: from the cuts of the
//! toolpath themselves, as the shapes they are.
//!
//! # Why a free answer is right
//!
//! The question: a part of radius `ρ` stands at `q`, seen from above, with its
//! bottom at height `H`. Is there stock less than `ρ` from `q` and above `H`?
//!
//! 1. **What a cut takes away.** With the tip at the point `c` and height `z`
//!    the flutes take away every point at a distance `d ≤ R` from `c` between
//!    the heights `z + h(d)` and `z + F`. `R` is the radius of the cutter, `h`
//!    its lower side ([`Profile::h`], never below the true one) and `F` the
//!    length of the flutes. `R` counts [`THIN`] larger than it is: two cuts side
//!    by side whose edges meet exactly leave a fin between them that has no
//!    width, and it is no material. Each cut is off by that much and no more;
//!    it does not add up. Nothing above `z + F` is counted, although the shank
//!    was there too: that is what keeps a wall that leans in by less than the
//!    allowance at each level from being taken away bit by bit.
//! 2. **Which cuts count.** Only moves that are kept, and only once the check of
//!    the move is over. A move is a line or an arc, as it is in the program.
//!    What is not one of the two (a helix, an arc in a plane that is not level, a
//!    spline) counts as chords at most [`FINE`] beside it, with `R` smaller by
//!    that much.
//! 3. **One column.** A point `p` seen from above is free above `H` when a chain
//!    of cuts holds it: the first reaches from `H` or lower up to some height,
//!    the next from there or lower up to a greater one, and so on up to the
//!    height above which the map (or the layers of the stock) has no material
//!    at `p`. By 1 there is then no material at any height above `H`.
//! 4. **All columns at once.** Two ways, and each covers every column:
//!    - *The same way again* ([`Cuts::same_way`]). A cut at `c` with
//!      `|q − c| + ρ ≤ R` holds the whole disc of the part, since a point at
//!      most `ρ` from `q` is at most `R` from `c`. For a straight move from
//!      `q₀` to `q₁` it is enough to look at the ends: a line holds with two
//!      points all the points between them, and the distance between two points
//!      that go evenly along two lines is greatest at an end. Between two points
//!      of an arc the line is at most the height of the arc over its chord away
//!      from it, which is added. In a rotary Setup the two places of a cut are
//!      those at the angles A that the part has at its ends: A goes evenly too,
//!      so the part and the cut are at the same angle all the way, and seen
//!      along the tool the stock is as if it did not turn.
//!    - *Piece by piece* ([`Cuts::swept`]). The cells of the map that may hold
//!      material and that come within `ρ` of the move are looked at as boxes,
//!      as far as they are in the block that the toolpath began with.
//!      A box is free when it is farther than `ρ` from the move, or when a chain
//!      holds all of it: a cut holds a box when it holds the farthest corner,
//!      since the points nearer than some distance are a convex shape. A box
//!      that is neither is cut in four. When the middle of a box is within `ρ`
//!      and no chain holds it, or a box is as small as [`SMALLEST`], or it takes
//!      too many boxes, the answer is "not free".
//!
//! So "free" is proved, and everything else is taken as entry, as the map said.
//! The part is [`FINE`] wider in these answers than it is, for the arcs whose
//! chords are asked about.
//!
//! # How far it goes in at the most
//!
//! The part is [`super::FLUTE_GAP`] slimmer than the cutter, so that is how far
//! the shank may be in a wall, whatever was touched before. To it come
//! [`THIN`], and what is between two places of a move that were looked at
//! ([`super::UNSEEN_ENTRY`]): less than 0.005 mm in all.
//!
//! The walls of an earlier toolpath are not known as cuts. They are in the
//! layers of the stock, which hold what a 2-D or roughing toolpath cleared to
//! its tolerance, and else in the map. There the shank may be in the wall by
//! the 0.02 mm of the earlier toolpath and its own.

use super::{EPS, Part};
use crate::stock::{Profile, TopMap};
use fluut_geom::Point2;
use fluut_path::{AxisPos, Motion, Segment, linearize};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// How far the chords of a curve are from it, mm.
pub(super) const FINE: f64 = 0.002;
/// A cut takes away this much more at its sides than it does, mm: half the
/// thickness of the fins between two cuts that count as nothing.
const THIN: f64 = 0.002;
/// The heights of the map are rounded up by less than this, mm.
const ROUND: f64 = 1e-5;
/// Heights this close are the same, mm.
const SAME: f64 = 1e-9;
/// Half the side of the smallest box that is looked at, mm.
const SMALLEST: f64 = 5e-4;
/// The most boxes looked at for one answer.
const MOST_BOXES: usize = 50_000;
/// The most links of a chain.
const LINKS: usize = 64;
/// Rotary Setups: the cuts are found by X and by A in steps of this, degrees.
const TURN_BIN: f64 = 10.0;
/// Angles this close are the same, degrees.
const SAME_TURN: f64 = 1e-7;

/// Where a chain of cuts has to begin for a part with its bottom at `low`: the
/// stock may be [`EPS`] higher, as everywhere in the check and in Simulate, and
/// no more in all.
fn from(low: f64) -> f64 {
    low + EPS - ROUND
}

/// The way of the tip on one move, or on a piece of it.
#[derive(Copy, Clone, Debug)]
enum Way {
    /// A straight line; in a rotary Setup A goes evenly along it.
    Line {
        a: [f64; 3],
        b: [f64; 3],
        turn: (f64, f64),
    },
    /// A level arc of at most a half turn about `c`: every point of it is at
    /// the height `z` and within the angle whose half has the cosine `half` of
    /// the direction `mid`.
    Arc {
        c: [f64; 2],
        r: f64,
        mid: [f64; 2],
        half: f64,
        ends: [[f64; 2]; 2],
        z: f64,
    },
}

/// One cut.
#[derive(Copy, Clone, Debug)]
struct Cut {
    way: Way,
    /// How far the tool may be beside the way, mm.
    off: f64,
    /// How far above the way the tool came straight down, mm.
    drop: f64,
    /// The move is in the program. One that was left out counts only for the
    /// flute length that would keep it.
    kept: bool,
}

/// A place on a cut: the distance from the point asked about, seen from above,
/// the height of the tip, and where it is.
#[derive(Copy, Clone, Debug)]
struct Near {
    d: f64,
    z: f64,
    at: [f64; 2],
}

impl Cut {
    /// The lowest and the highest tip.
    fn heights(&self) -> (f64, f64) {
        match self.way {
            Way::Line { a, b, .. } => (a[2].min(b[2]), a[2].max(b[2])),
            Way::Arc { z, .. } => (z, z),
        }
    }

    /// The place on the cut nearest to `p`, seen from above, among those with
    /// the tip at `below` or lower.
    fn nearest(&self, p: [f64; 2], below: f64) -> Option<Near> {
        let far = |at: [f64; 2], z: f64| {
            let (dx, dy) = (p[0] - at[0], p[1] - at[1]);
            Near {
                d: (dx * dx + dy * dy).sqrt(),
                z,
                at,
            }
        };
        match self.way {
            Way::Line { a, b, .. } => {
                let d = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                // The part of the line that is low enough.
                let (mut t0, mut t1) = (0.0, 1.0);
                if a[2].max(b[2]) > below {
                    if a[2].min(b[2]) > below {
                        return None;
                    }
                    let t = ((below - a[2]) / d[2]).clamp(0.0, 1.0);
                    if d[2] > 0.0 {
                        t1 = t;
                    } else {
                        t0 = t;
                    }
                }
                let long = d[0] * d[0] + d[1] * d[1];
                let t = if long > 0.0 {
                    (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / long).clamp(t0, t1)
                } else if d[2] > 0.0 {
                    t0
                } else {
                    t1
                };
                Some(far([a[0] + t * d[0], a[1] + t * d[1]], a[2] + t * d[2]))
            }
            Way::Arc {
                c,
                r,
                mid,
                half,
                ends,
                z,
            } => {
                if z > below {
                    return None;
                }
                let u = [p[0] - c[0], p[1] - c[1]];
                let l = (u[0] * u[0] + u[1] * u[1]).sqrt();
                if l > 0.0 && u[0] * mid[0] + u[1] * mid[1] >= half * l {
                    let k = r / l;
                    return Some(Near {
                        d: (l - r).abs(),
                        z,
                        at: [c[0] + k * u[0], c[1] + k * u[1]],
                    });
                }
                let [e, f] = ends.map(|e| far(e, z));
                Some(if e.d <= f.d { e } else { f })
            }
        }
    }

    /// How far the straight line between two places of the cut is from it.
    fn bow(&self, p: &Near, q: &Near) -> f64 {
        let Way::Arc { r, .. } = self.way else {
            return 0.0;
        };
        let (dx, dy) = (p.at[0] - q.at[0], p.at[1] - q.at[1]);
        r - (r * r - 0.25 * (dx * dx + dy * dy)).max(0.0).sqrt()
    }

    /// By how many whole turns the angles near `turn` (degrees) are to go on to
    /// be those of the cut, in degrees.
    fn turns(&self, turn: f64) -> f64 {
        match self.way {
            Way::Line { turn: (a, b), .. } => 360.0 * ((0.5 * (a + b) - turn) / 360.0).round(),
            Way::Arc { .. } => 0.0,
        }
    }

    /// The place on the cut at the angle `turn` (degrees) nearest to `p`.
    fn at_turn(&self, p: [f64; 2], turn: f64) -> Option<Near> {
        let Way::Line {
            a,
            b,
            turn: (ta, tb),
        } = self.way
        else {
            return None;
        };
        if (tb - ta).abs() <= SAME_TURN {
            if (turn - ta).abs() > SAME_TURN {
                return None;
            }
            return self.nearest(p, f64::INFINITY);
        }
        let t = (turn - ta) / (tb - ta);
        if !(-1e-9..=1.0 + 1e-9).contains(&t) {
            return None;
        }
        let at = |k: usize| a[k] + t.clamp(0.0, 1.0) * (b[k] - a[k]);
        let (dx, dy) = (p[0] - at(0), p[1] - at(1));
        Some(Near {
            d: (dx * dx + dy * dy).sqrt(),
            z: at(2),
            at: [at(0), at(1)],
        })
    }
}

/// How high a cut clears what is asked about, if it does so from `w` or lower.
/// `at` gives, for the place nearest to it with the tip at some height or
/// lower, the height of the tip there, how much higher the cutter is at the
/// farthest point, and how high the flutes reach.
///
/// On a slope (`slope`) the nearest place may be too high for the corner of the
/// cutter. The lower side is no lower farther out, so no place is good that is
/// higher than `w` less what the corner needs at the last one; and the next one
/// is looked for below that.
fn on_slope(w: f64, slope: bool, at: impl Fn(f64) -> Option<(f64, f64, f64)>) -> Option<f64> {
    let mut below = w;
    for _ in 0..if slope { 8 } else { 1 } {
        let (z, up, top) = at(below)?;
        if z + up <= w {
            return Some(top);
        }
        // A little lower, so that it comes to an end.
        below = below.min(w - up) - 1e-6;
    }
    None
}

/// The part that is asked about, on a straight move.
#[derive(Copy, Clone, Debug)]
pub(super) struct Ask<'a> {
    pub a: &'a AxisPos,
    pub b: &'a AxisPos,
    /// No stock within the part's radius of the move is higher than this.
    pub top: f64,
}

/// The cuts of the toolpath so far.
#[derive(Debug)]
pub(super) struct Cuts {
    /// Radius of the cutter, [`THIN`] wider, and its lower side.
    radius: f64,
    profile: Profile,
    /// Length of the flutes: the bottom of the part, mm.
    flutes: f64,
    /// Radius of the part.
    part: f64,
    rotary: bool,
    /// Planar: the box that the stock had before the toolpath, seen from above:
    /// the lower and the upper corner. The cells of the map stick out of it.
    block: Option<[[f64; 2]; 2]>,
    cuts: Vec<Cut>,
    /// The cuts that come through each square of the plan.
    bins: BTreeMap<(i32, i32), Vec<u32>>,
    bin: f64,
    /// The flute length found so far that every move left out needs.
    need: AtomicU64,
}

impl Cuts {
    /// For the part `part`, the cutter above its flutes, with all material in
    /// `block`, or anywhere.
    pub fn new(part: &Part, profile: Profile, rotary: bool, block: Option<[[f64; 2]; 2]>) -> Cuts {
        Cuts {
            radius: profile.radius + THIN,
            profile,
            flutes: part.bottom,
            part: part.radius,
            rotary,
            block,
            cuts: Vec::new(),
            bins: BTreeMap::new(),
            bin: (0.5 * profile.radius).clamp(0.5, 4.0),
            need: AtomicU64::new(part.bottom.to_bits()),
        }
    }

    /// Takes the cutting moves of `segs` in; `kept` when they are in the
    /// program.
    pub fn add<'s>(&mut self, segs: impl IntoIterator<Item = &'s Segment>, kept: bool) {
        for seg in segs {
            let Some(m) = seg.motion() else { continue };
            if m.motion == Motion::Rapid {
                continue;
            }
            match seg {
                Segment::Cycle { at, cycle, .. } => {
                    let p = [at.xyz.x(), at.xyz.y(), cycle.depth_z];
                    let a = at.a.unwrap_or(0.0);
                    self.line(p, p, (a, a), 0.0, kept);
                }
                Segment::Line { a, b, .. } | Segment::Rotary { a, b, .. } => {
                    self.straight(a, b, 0.0, kept);
                }
                Segment::Arc {
                    a,
                    b,
                    centre,
                    normal,
                    sweep,
                    ..
                } if !self.rotary
                    && normal.get().z().abs() >= 1.0 - 1e-12
                    && a.xyz.z() == b.xyz.z() =>
                {
                    let ccw = sweep * normal.get().z().signum();
                    self.arc(a, [centre.x(), centre.y()], ccw, kept);
                }
                _ => {
                    for l in linearize(seg, FINE) {
                        if let (Some(a), Some(b)) = (l.start(), l.end()) {
                            // A spline may be that much lower too.
                            self.straight(a, b, FINE, kept);
                        }
                    }
                }
            }
        }
    }

    fn straight(&mut self, a: &AxisPos, b: &AxisPos, off: f64, kept: bool) {
        let at = |p: &AxisPos| [p.xyz.x(), p.xyz.y(), p.xyz.z()];
        let turn = (a.a.unwrap_or(0.0), b.a.unwrap_or(0.0));
        self.line(at(a), at(b), turn, off, kept);
    }

    fn line(&mut self, a: [f64; 3], b: [f64; 3], turn: (f64, f64), off: f64, kept: bool) {
        // Straight up or down the lowest place takes away all there is, up to
        // the end of the flutes at the highest.
        let (a, b, drop) = if (a[0], a[1], turn.0) == (b[0], b[1], turn.1) {
            let low = [a[0], a[1], a[2].min(b[2])];
            (low, low, (a[2] - b[2]).abs())
        } else {
            (a, b, 0.0)
        };
        let cut = Cut {
            way: Way::Line { a, b, turn },
            off,
            drop,
            kept,
        };
        let k = self.cuts.len() as u32;
        self.cuts.push(cut);
        let (p, q) = if self.rotary {
            // By X and A.
            ([a[0], turn.0], [b[0], turn.1])
        } else {
            ([a[0], a[1]], [b[0], b[1]])
        };
        let size = self.sizes();
        let steps = (0..2)
            .map(|i| ((q[i] - p[i]).abs() / size[i]).ceil())
            .fold(1.0, f64::max) as usize;
        let at = |i: usize, t: usize| p[i] + (q[i] - p[i]) * t as f64 / steps as f64;
        let mut last = None;
        for t in 0..steps {
            let span = |i: usize| (at(i, t).min(at(i, t + 1)), at(i, t).max(at(i, t + 1)));
            let (x, y) = (span(0), span(1));
            for i in self.squares(0, x) {
                for j in self.squares(1, y) {
                    let key = self.key(i, j);
                    if last == Some(key) {
                        continue;
                    }
                    last = Some(key);
                    let v = self.bins.entry(key).or_default();
                    if v.last() != Some(&k) {
                        v.push(k);
                    }
                }
            }
        }
    }

    /// A level arc from `a` about `c` over `sweep`, counter-clockwise when it
    /// is above 0, in pieces of an eighth of a turn at most.
    fn arc(&mut self, a: &AxisPos, c: [f64; 2], sweep: f64, kept: bool) {
        let from = [a.xyz.x() - c[0], a.xyz.y() - c[1]];
        let r = (from[0] * from[0] + from[1] * from[1]).sqrt();
        let n = (sweep.abs() / (0.25 * PI)).ceil().max(1.0) as usize;
        let one = sweep / n as f64;
        let turned = |by: f64| {
            let (s, k) = libm::sincos(by);
            [from[0] * k - from[1] * s, from[0] * s + from[1] * k]
        };
        for i in 0..n {
            let ends = [i, i + 1].map(|i| {
                let v = turned(one * i as f64);
                [c[0] + v[0], c[1] + v[1]]
            });
            let m = turned(one * (i as f64 + 0.5));
            let k = self.cuts.len() as u32;
            self.cuts.push(Cut {
                way: Way::Arc {
                    c,
                    r,
                    mid: if r > 0.0 {
                        m.map(|v| v / r)
                    } else {
                        [1.0, 0.0]
                    },
                    half: libm::cos(0.5 * one),
                    ends,
                    z: a.xyz.z(),
                },
                off: 0.0,
                drop: 0.0,
                kept,
            });
            // Round the piece: its ends and its middle, and the corner of the
            // lines that touch it at its ends.
            let out = 1.0 / libm::cos(0.5 * one);
            let far = [c[0] + out * m[0], c[1] + out * m[1]];
            let span = |i: usize| {
                let (p, q, m) = (ends[0][i], ends[1][i], far[i]);
                (p.min(q).min(m), p.max(q).max(m))
            };
            for i in self.squares(0, span(0)) {
                for j in self.squares(1, span(1)) {
                    self.bins.entry((i, j)).or_default().push(k);
                }
            }
        }
    }

    fn sizes(&self) -> [f64; 2] {
        [self.bin, if self.rotary { TURN_BIN } else { self.bin }]
    }

    fn squares(&self, axis: usize, (lo, hi): (f64, f64)) -> std::ops::RangeInclusive<i32> {
        let s = self.sizes()[axis];
        (lo / s).floor() as i32..=(hi / s).floor() as i32
    }

    /// Whole turns of A are the same.
    fn key(&self, i: i32, j: i32) -> (i32, i32) {
        if self.rotary {
            (i, j.rem_euclid((360.0 / TURN_BIN) as i32))
        } else {
            (i, j)
        }
    }

    /// The cuts that come through the squares within `r` of `p` (in a rotary
    /// Setup `p` is X and A, and `r` is for X).
    fn about(&self, p: [f64; 2], r: f64) -> Vec<u32> {
        let ry = if self.rotary { SAME_TURN } else { r };
        let mut out: Vec<u32> = Vec::new();
        let mut from = 0;
        for i in self.squares(0, (p[0] - r, p[0] + r)) {
            for j in self.squares(1, (p[1] - ry, p[1] + ry)) {
                if let Some(v) = self.bins.get(&self.key(i, j)) {
                    out.extend(v);
                    from += 1;
                }
            }
        }
        if from > 1 {
            out.sort_unstable();
            out.dedup();
        }
        out
    }

    /// The part's radius as it is asked about.
    fn wide(&self) -> f64 {
        self.part + FINE
    }

    /// Whether the part, with its bottom at `low` or higher on the move `ask`,
    /// has all its way along cuts that the tool has made before: see the
    /// module's text, 4, the first way.
    pub fn same_way(&self, ask: &Ask, low: f64) -> bool {
        self.along(ask, low, self.flutes, false)
    }

    /// As [`Cuts::same_way`] for flutes of the length `flutes`; with `all` the
    /// moves that were left out count too.
    fn along(&self, ask: &Ask, low: f64, flutes: f64, all: bool) -> bool {
        // How far the tool may have been beside the move.
        let slack = self.radius - self.wide();
        if slack <= 0.0 {
            return false;
        }
        let (p, q) = (
            [ask.a.xyz.x(), ask.a.xyz.y()],
            [ask.b.xyz.x(), ask.b.xyz.y()],
        );
        let (ta, tb) = (ask.a.a.unwrap_or(0.0), ask.b.a.unwrap_or(0.0));
        let near = self.about([p[0], if self.rotary { ta } else { p[1] }], slack);
        let mut w = from(low);
        for _ in 0..LINKS {
            if w >= ask.top - ROUND {
                return true;
            }
            let mut best = w;
            for &k in near.iter().rev() {
                let c = &self.cuts[k as usize];
                let (lo, hi) = c.heights();
                if !(c.kept || all) || lo > w || hi + c.drop + flutes <= best {
                    continue;
                }
                let of = |below: f64| {
                    if self.rotary {
                        // As many turns on at both ends, so that A is the same
                        // all the way between them.
                        let on = c.turns(0.5 * (ta + tb));
                        let q = [c.at_turn(p, ta + on)?, c.at_turn(q, tb + on)?];
                        return (q[0].z.max(q[1].z) <= below).then_some(q);
                    }
                    Some([c.nearest(p, below)?, c.nearest(q, below)?])
                };
                let found = on_slope(w, lo < hi, |below| {
                    let [u, v] = of(below)?;
                    let d = u.d.max(v.d) + c.bow(&u, &v) + c.off;
                    let up = self.lift(d + self.wide()) + self.lower(c);
                    let top = u.z.min(v.z) + c.drop + flutes - self.lower(c);
                    (d <= slack).then_some((u.z.max(v.z), up, top))
                });
                if let Some(r) = found {
                    best = best.max(r);
                    if best >= ask.top - ROUND {
                        break;
                    }
                }
            }
            if best <= w {
                return false;
            }
            w = best + SAME;
        }
        false
    }

    /// The height of the lower side of the cutter `d` from its axis.
    fn lift(&self, d: f64) -> f64 {
        self.profile.h(d.min(self.profile.radius))
    }

    /// How much the tip may be lower or higher than the way says.
    fn lower(&self, c: &Cut) -> f64 {
        c.off
    }

    /// Whether the part, with its bottom at `low` or higher on the move `ask`,
    /// goes through nothing that `map` has and the cuts have not taken away:
    /// see the module's text, 4, the second way. Planar maps only.
    pub fn swept(&self, ask: &Ask, low: f64, map: &TopMap) -> bool {
        self.pieces(ask, low, map, self.flutes, false)
    }

    fn pieces(&self, ask: &Ask, low: f64, map: &TopMap, flutes: f64, all: bool) -> bool {
        if self.rotary {
            return false;
        }
        let (a, b) = (
            [ask.a.xyz.x(), ask.a.xyz.y()],
            [ask.b.xyz.x(), ask.b.xyz.y()],
        );
        let mut look = Look {
            of: self,
            a,
            b,
            top: ask.top,
            wide: Vec::new(),
            near: Vec::new(),
            cell: ([0.0; 2], [0.0; 2]),
            some: true,
            flutes,
            all,
            left: MOST_BOXES,
            last: 0,
        };
        look.gather(from(low));
        let (pa, pb) = (Point2::new(a[0], a[1]), Point2::new(b[0], b[1]));
        let half = 0.5 * map.cell();
        map.cells_above(pa, pb, self.wide(), from(low), |mid, v| {
            // The part of the cell that is in the block.
            let (mut m, mut h) = (mid, [half; 2]);
            if let Some([lo, hi]) = self.block {
                for i in 0..2 {
                    let (a, b) = ((mid[i] - half).max(lo[i]), (mid[i] + half).min(hi[i]));
                    if a >= b {
                        return true;
                    }
                    (m[i], h[i]) = (0.5 * (a + b), 0.5 * (b - a));
                }
            }
            look.cell = (m, h);
            look.narrow();
            look.free(m, h, from(low), v.min(ask.top))
        })
    }

    /// The flute length that a move left out needs on its piece `ask`, with the
    /// tip at `low` or higher, when every move is kept: the smallest, to
    /// 0.1 mm, with which the part is free all along the piece. No less than
    /// what an earlier piece needs.
    pub fn need(&self, ask: &Ask, low: f64, map: &TopMap) -> f64 {
        let seen = f64::from_bits(self.need.load(Relaxed));
        let free = |f: f64| {
            from(low + f) >= ask.top - ROUND
                || self.along(ask, low + f, f, true)
                || self.pieces(ask, low + f, map, f, true)
        };
        if free(seen) {
            return seen;
        }
        let (mut lo, mut hi) = ((seen * 10.0).floor(), ((ask.top - low - EPS) * 10.0).ceil());
        while hi - lo > 1.0 {
            let m = (0.5 * (lo + hi)).floor();
            if free(0.1 * m) {
                hi = m;
            } else {
                lo = m;
            }
        }
        let need = 0.1 * hi;
        self.need.store(need.to_bits(), Relaxed);
        need
    }
}

/// One answer of [`Cuts::swept`].
struct Look<'c> {
    of: &'c Cuts,
    a: [f64; 2],
    b: [f64; 2],
    /// The highest material anywhere under the part.
    top: f64,
    /// The cuts near the move, the highest first.
    wide: Vec<u32>,
    /// Those of them that come near the cell looked at, and its middle and half
    /// its sides.
    near: Vec<u32>,
    cell: ([f64; 2], [f64; 2]),
    /// `wide` has only the highest level that is low enough: most boxes need
    /// no other.
    some: bool,
    flutes: f64,
    all: bool,
    /// Boxes that may still be looked at.
    left: usize,
    /// The cut in `near` that held the last box.
    last: usize,
}

impl Look<'_> {
    /// Finds the cuts that can hold a box within the part's radius of the
    /// move: those at the highest level under `w`, or all under the top.
    fn gather(&mut self, w: f64) {
        let c = self.of;
        let r = c.radius + c.wide();
        let lo = [0, 1].map(|i| self.a[i].min(self.b[i]) - r);
        let hi = [0, 1].map(|i| self.a[i].max(self.b[i]) + r);
        let mut near = Vec::new();
        for i in c.squares(0, (lo[0], hi[0])) {
            for j in c.squares(1, (lo[1], hi[1])) {
                near.extend(c.bins.get(&(i, j)).into_iter().flatten());
            }
        }
        let of = |k: u32| &c.cuts[k as usize];
        let below = if self.some { w } else { self.top };
        near.retain(|&k| (of(k).kept || self.all) && of(k).heights().0 <= below);
        if self.some {
            let high = (near.iter())
                .map(|&k| of(k).heights().1)
                .filter(|&z| z <= w)
                .fold(f64::NEG_INFINITY, f64::max);
            near.retain(|&k| of(k).heights().1 >= high - EPS);
        }
        near.sort_by(|&p, &q| {
            (of(q).heights().1)
                .total_cmp(&of(p).heights().1)
                .then(q.cmp(&p))
        });
        near.dedup();
        self.wide = near;
        self.narrow();
    }

    /// Takes those of the cuts that can hold a part of the cell.
    fn narrow(&mut self) {
        let (mid, half) = self.cell;
        let r = self.of.radius + (half[0] * half[0] + half[1] * half[1]).sqrt();
        self.near.clear();
        for &k in &self.wide {
            let near = self.of.cuts[k as usize].nearest(mid, f64::INFINITY);
            if near.is_some_and(|n| n.d <= r) {
                self.near.push(k);
            }
        }
        self.last = 0;
    }

    /// Whether a chain of cuts holds the box round `mid`, `half` to each side,
    /// from `w` up to `top`.
    fn held(&mut self, mid: [f64; 2], half: [f64; 2], mut w: f64, top: f64) -> bool {
        for _ in 0..LINKS {
            if w >= top - ROUND {
                return true;
            }
            let n = self.near.len();
            let next = (0..n).map(|i| (self.last + i) % n).find_map(|i| {
                let r = self.reach(&self.of.cuts[self.near[i] as usize], mid, half, w)?;
                (r > w).then_some((i, r))
            });
            let Some((i, r)) = next else {
                return false;
            };
            self.last = i;
            w = r + SAME;
        }
        false
    }

    /// How high the cut `c` clears the whole box, if it does so from `w` or
    /// lower.
    fn reach(&self, c: &Cut, mid: [f64; 2], half: [f64; 2], w: f64) -> Option<f64> {
        let of = self.of;
        let (lo, hi) = c.heights();
        if lo > w || hi + c.drop + self.flutes <= w {
            return None;
        }
        on_slope(w, lo < hi, |below| {
            let p = c.nearest(mid, below)?;
            if p.d > of.radius {
                return None;
            }
            let dx = (mid[0] - p.at[0]).abs() + half[0];
            let dy = (mid[1] - p.at[1]).abs() + half[1];
            let d = (dx * dx + dy * dy).sqrt() + c.off;
            let top = p.z + c.drop + self.flutes - of.lower(c);
            (d <= of.radius).then(|| (p.z, of.lift(d) + of.lower(c), top))
        })
    }

    /// Whether no material is in the box and under the part.
    fn free(&mut self, mid: [f64; 2], half: [f64; 2], w: f64, top: f64) -> bool {
        if w >= top - ROUND || self.beside(mid, half) || self.held(mid, half, w, top) {
            return true;
        }
        let small = half[0].max(half[1]) <= SMALLEST || self.left == 0;
        if small || !self.held(mid, [0.0; 2], w, top) {
            if self.some {
                // Perhaps with the other levels.
                self.some = false;
                self.gather(w);
                return self.free(mid, half, w, top);
            }
            if small || !self.beside(mid, [0.0; 2]) {
                return false;
            }
        }
        self.left -= 1;
        let h = half.map(|v| 0.5 * v);
        [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .iter()
            .all(|(i, j)| self.free([mid[0] + i * h[0], mid[1] + j * h[1]], h, w, top))
    }

    /// Whether the whole box is farther from the move than the part reaches.
    fn beside(&self, mid: [f64; 2], half: [f64; 2]) -> bool {
        let r = self.of.wide() + (half[0] * half[0] + half[1] * half[1]).sqrt();
        let d = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        let v = [mid[0] - self.a[0], mid[1] - self.a[1]];
        let t = if long > 0.0 {
            ((v[0] * d[0] + v[1] * d[1]) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let e = [v[0] - t * d[0], v[1] - t * d[1]];
        e[0] * e[0] + e[1] * e[1] >= r * r
    }
}
