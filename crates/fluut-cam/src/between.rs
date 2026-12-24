// SPDX-License-Identifier: MIT OR Apache-2.0

//! What a tool can meet between two places it was looked at, for the rotary
//! types (D09 §5.5, #185).
//!
//! A drop says how low the tool may go at one place. The path between two
//! places is a chord: X, A and the radius go evenly from one to the other.
//! Probing the middle of the chord cannot show that the rest is free: an
//! edge or a thin fin may be beside it. Here a chord is taken only when one
//! of three arguments shows that no point of the part gets deeper into the
//! tool than [`Between::safe`] anywhere on it. A chord without a proof is
//! halved, and at the last level the path goes over it at a radius that a
//! larger tool, which holds the tool at every place of the chord, shows to
//! be free.
//!
//! All of them look from the tool: the part turns by the span's angle `Δ`
//! about X while the tool goes along X and up or down, so that a point of
//! the part moves past the tool. Its way is a straight line but for the arc
//! of the turn, `far·Δ²/8` at most ([`Move::sag`]), where `far` is the
//! radius of the part where the tool is ([`Reach`]). At both ends the point
//! is outside the tool, since the path is nowhere below the drop there. The
//! tool is convex: a disc of radius `f`, all that is above it, and a ball
//! of the corner radius `c` rolled round that.
//!
//! 1. **A short way.** A line of length `2e` between two points outside such
//!    a tool gets at most `c − √(c² − e²)` into it: a point deeper than that
//!    is in a ball of radius `c` inside the tool, and every line through it
//!    has a longer part in that ball (the product of the two parts of a
//!    chord of a ball does not depend on its direction).
//! 2. **Nothing higher around.** A point that gets into the tool is, at
//!    either end, within the tool's radius and its way of the tool's axis.
//!    When nothing of the part there is above the plane of the tool's tip,
//!    at both ends, the point is below that plane all the way.
//! 3. **A larger tool against the surface.** A ball on the tool's own
//!    contact normal, large enough to hold the tool at every place from one
//!    end to the middle of the chord. When the part is clear of it, it is
//!    clear of the tool all that way. On a flat or bulging surface the ball
//!    can be large, and then it stands only `way²/2M` off the surface.
//!
//! What is taken as given: the drops themselves are right (D07), and the
//! part has no point outside the boxes of its faces and edges.

use crate::cutter::Cutter;
use crate::surface::{Hit, SurfaceQuery};
use fluut_geom::Vec2;

/// The largest ball of argument 3, mm.
const BIG: f64 = 2000.0;
/// What a larger tool of argument 3 is larger by, at least, mm.
const SMALL: f64 = 1e-3;
/// Radii this near are the same, mm: a drop is only found to 1e-7.
const SAME: f64 = 2e-7;

/// The part of [`Between::safe`] that a larger tool may stand off.
const ROOM: f64 = 0.9;

/// Gives the query for the part turned by an angle.
pub(crate) trait Look {
    /// The query at A = `a` degrees; `None` if it cannot be built.
    fn at(&mut self, a: f64) -> Option<&SurfaceQuery<'_>>;
}

/// One query, whatever the angle: for ways along X.
#[derive(Debug)]
pub(crate) struct Fixed<'q>(pub &'q SurfaceQuery<'q>);

impl Look for Fixed<'_> {
    fn at(&mut self, _: f64) -> Option<&SurfaceQuery<'_>> {
        Some(self.0)
    }
}

/// A place of the path, not below the drop there.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Place {
    pub x: f64,
    /// Degrees.
    pub a: f64,
    /// Radius of the tool's tip.
    pub r: f64,
    /// Rise of the drop along X and along the turn ([`Hit::grad`]); 0 where
    /// the path is not on the part. It only chooses the ball of argument 3.
    pub grad: Vec2,
}

/// The path from the place before.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Way {
    pub to: Place,
    /// Nothing shows that the chord is free: go at this radius or above.
    pub over: Option<f64>,
}

/// How the part moves past the tool on a chord.
#[derive(Copy, Clone, Debug)]
struct Move {
    /// Radians, along X and along the radius; not negative.
    turn: f64,
    dx: f64,
    dr: f64,
    /// How far any point can get off its straight line.
    sag: f64,
}

impl Move {
    fn new(a: &Place, b: &Place, far: f64) -> Move {
        let turn = (b.a - a.a).abs().to_radians();
        Move {
            turn,
            dx: (b.x - a.x).abs(),
            dr: (b.r - a.r).abs(),
            sag: far * turn * turn / 8.0,
        }
    }

    /// Longest way of a point at most `far` from the axis, across the tool.
    fn across(&self, far: f64) -> f64 {
        libm::hypot(self.dx, far * self.turn)
    }

    /// The same, in all.
    fn length(&self, far: f64) -> f64 {
        libm::hypot(self.dx, far * self.turn + self.dr)
    }
}

/// The tool and what is allowed.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Between {
    /// The tool grown by the stock to leave, and that stock.
    cutter: Cutter,
    stock: f64,
    /// The path goes no lower.
    bottom: f64,
    /// A chord may get this deep into the part: the distance from the tool's
    /// surface.
    safe: f64,
    /// A chord may be this far off the drop at its middle.
    off: f64,
    /// How often a chord is halved.
    levels: u32,
    /// The core: the points of the tool deeper than `safe`. Its corner
    /// radius, the radius of its disc, and that disc over the tool's tip.
    corner: f64,
    flat: f64,
    up: f64,
}

impl Between {
    /// For `cutter` grown by `stock`.
    pub fn new(cutter: Cutter, stock: f64, bottom: f64, safe: f64, off: f64, levels: u32) -> Self {
        let safe = safe.min(0.5 * cutter.radius());
        let corner = (cutter.corner() - safe).max(0.0);
        Between {
            cutter,
            stock,
            bottom,
            safe,
            off,
            levels,
            corner,
            flat: cutter.radius() - safe - corner,
            up: cutter.corner().max(safe),
        }
    }

    /// With the whole tool as its core.
    fn whole(&self) -> Between {
        Between {
            safe: 0.0,
            corner: self.cutter.corner(),
            flat: self.cutter.flat_radius(),
            up: self.cutter.corner(),
            ..*self
        }
    }

    pub fn radius(&self) -> f64 {
        self.cutter.radius()
    }

    /// The place on the part at `x`, A = `a`. Where there is no query, over
    /// the whole part.
    pub fn place(&self, look: &mut dyn Look, x: f64, a: f64, far: f64) -> Place {
        match look.at(a) {
            Some(q) => self.on(q.drop(x, 0.0), x, a),
            None => Place {
                x,
                a,
                r: self.over_all(far),
                grad: Vec2::new(0.0, 0.0),
            },
        }
    }

    /// The place of a drop.
    pub fn on(&self, hit: Option<Hit>, x: f64, a: f64) -> Place {
        match hit {
            Some(h) if h.tip >= self.bottom => Place {
                x,
                a,
                r: h.tip,
                grad: h.grad,
            },
            _ => Place {
                x,
                a,
                r: self.bottom,
                grad: Vec2::new(0.0, 0.0),
            },
        }
    }

    fn over_all(&self, far: f64) -> f64 {
        (far + self.stock.max(0.0)).max(self.bottom)
    }

    /// The way from `a` to `b` as chords that are free, and the last pieces
    /// where that is not shown, with the radius that is.
    pub fn ways(&self, look: &mut dyn Look, a: Place, b: Place, far: f64) -> Vec<Way> {
        let mut out = Vec::new();
        self.split(look, a, b, far, 0, &mut out);
        out
    }

    fn split(
        &self,
        look: &mut dyn Look,
        a: Place,
        b: Place,
        far: f64,
        level: u32,
        out: &mut Vec<Way>,
    ) {
        let m = Move::new(&a, &b, far);
        let level_ends = m.dr <= SAME;
        let short = self.short(&m, far);
        let below = (level_ends || !short) && self.nothing_higher(look, &a, &b, &m, far);
        let free = short || below || self.held(look, &a, &b, far);
        if !(free && below && level_ends) {
            let mid = self.place(look, 0.5 * (a.x + b.x), 0.5 * (a.a + b.a), far);
            let near = (mid.r - 0.5 * (a.r + b.r)).abs() <= self.off;
            if level == self.levels {
                // Still not near: the drop jumps, as beside a wall. The whole
                // tool goes over it, not the core alone, so that the path
                // does not cut the corner.
                let over = if near {
                    (!free).then(|| self.over(look, &a, &b, far))
                } else {
                    Some(self.whole().over(look, &a, &b, far))
                };
                out.push(Way { to: b, over });
                return;
            }
            if !(free && near) {
                self.split(look, a, mid, far, level + 1, out);
                self.split(look, mid, b, far, level + 1, out);
                return;
            }
        }
        out.push(Way { to: b, over: None });
    }

    /// Argument 1.
    fn short(&self, m: &Move, far: f64) -> bool {
        let (c, e) = (self.cutter.corner(), 0.5 * m.length(far));
        e < c && c - (c * c - e * e).sqrt() + m.sag <= self.safe
    }

    /// Argument 2.
    fn nothing_higher(
        &self,
        look: &mut dyn Look,
        a: &Place,
        b: &Place,
        m: &Move,
        far: f64,
    ) -> bool {
        let spare = self.safe - m.sag;
        let Some(disc) = Cutter::flat(2.0 * (self.flat + self.corner + m.across(far))) else {
            return false;
        };
        spare > 0.0
            && [a, b].into_iter().all(|p| {
                let tip = p.r - self.stock + spare;
                look.at(p.a)
                    .is_some_and(|q| !q.any_above(&disc, p.x, 0.0, tip))
            })
    }

    /// Argument 3, from either end to the middle.
    fn held(&self, look: &mut dyn Look, a: &Place, b: &Place, far: f64) -> bool {
        let mut from = |p, to| self.held_from(look, p, to, far) || self.beside(look, p, to, far);
        from(a, b) && from(b, a)
    }

    /// As [`Between::held_from`], beside a wall: with a wide flat tool that
    /// stands against the wall instead of the ball, which would reach far
    /// below the tool there. The core at `t` is within the radius `f + c` of
    /// the places `(t dx, h sin α)` with `h` up to the end of the part, and
    /// not lower than `C cos α − f sin α − c`.
    fn beside(&self, look: &mut dyn Look, p: &Place, to: &Place, far: f64) -> bool {
        let (c, f) = (self.corner, self.flat);
        let rise = p.grad.length();
        let c0 = p.r - self.stock + self.up;
        let (dx, dr) = (0.5 * (to.x - p.x), 0.5 * (to.r - p.r));
        let low = c0.min(c0 + dr);
        if rise < 1.0 || low < 0.0 {
            return false;
        }
        let (s, k) = libm::sincos(0.5 * (to.a - p.a).to_radians());
        let tip = low * k - f * s.abs() - c;
        // All these places are in a rectangle.
        let (y0, y1) = ((0.0f64).min(s * (far + c)), (0.0f64).max(s * (far + c)));
        let mut m = ((dx * dx + (y1 - y0) * (y1 - y0)) / self.safe).max(SMALL);
        while m + self.radius() <= BIG {
            let (mx, my) = (-m * p.grad.x() / rise, -m * p.grad.y() / rise);
            let most = [(0.0, y0), (0.0, y1), (dx, y0), (dx, y1)]
                .into_iter()
                .fold(0.0, |a: f64, (x, y)| a.max(libm::hypot(x - mx, y - my)));
            if most - m <= ROOM * self.safe {
                return Cutter::flat(2.0 * (most + f + c))
                    .zip(look.at(p.a))
                    .is_some_and(|(wide, q)| !q.any_above(&wide, p.x + mx, my, tip));
            }
            m *= 1.5;
        }
        false
    }

    /// Argument 3 from `p` to the middle of its chord to `to`.
    ///
    /// In the frame of the part turned to `p`: the middle of the tool's disc
    /// at `t` from 0 to 1 is `(x, C sin α, C cos α)` and its rim is at
    /// `f(cos ψ, sin ψ cos α, −sin ψ sin α)` from there. The squared
    /// distance of the rim from the ball's middle is
    /// `K + 2f(u cos ψ + v sin ψ)`, so its largest is `K + 2f√(u² + v²)`.
    /// A distance from a point or a ray is convex, so between two values of
    /// `t` it is at most the larger one and the arc over the chord.
    fn held_from(&self, look: &mut dyn Look, p: &Place, to: &Place, far: f64) -> bool {
        const PARTS: u32 = 2;
        let (c, f) = (self.corner, self.flat);
        // The disc's distance from the axis at both ends.
        let c0 = p.r - self.stock + self.up;
        let (dx, dr) = (0.5 * (to.x - p.x), 0.5 * (to.r - p.r));
        let turn = 0.5 * (to.a - p.a).to_radians();
        // The slope of the surface, and the direction in which it rises.
        let rise = p.grad.length();
        let cos = 1.0 / (1.0 + rise * rise).sqrt();
        let sin = rise * cos;
        let way2 = dx * dx + dr * dr + c0 * c0 * turn * turn;
        let up = (far + c - c0.min(c0 + dr)).max(0.0);
        let curve =
            (c0.abs().max((c0 + dr).abs()) + f + far + c) * turn * turn + 2.0 * (dr * turn).abs();
        // The ball about `(mx, my, mz)`, `m` from the rim along the normal,
        // and the radius with which it holds the disc.
        let hold = |m: f64| {
            let back = if rise > 0.0 {
                (m * sin - f) / rise
            } else {
                0.0
            };
            let (mx, my, mz) = (-back * p.grad.x(), -back * p.grad.y(), c0 + m * cos);
            let mut most = 0.0f64;
            for i in 0..=PARTS {
                let t = f64::from(i) / f64::from(PARTS);
                let (s, k) = libm::sincos(t * turn);
                let d = c0 + t * dr;
                let (x, y, z) = (t * dx - mx, d * s - my, d * k - mz);
                let rim = libm::hypot(x, y * k - z * s);
                let near = (x * x + y * y + z * z + f * f + 2.0 * f * rim).sqrt();
                // The tool's side, up to where the part ends: from the ray
                // that goes up from the ball's middle.
                let aside = libm::hypot(x, y + up * s) + f;
                let under = (f * s.abs() - z - up * k).max(0.0);
                most = most.max(near).max(libm::hypot(aside, under));
            }
            ((mx, my, mz), most + curve / f64::from(8 * PARTS * PARTS))
        };
        // The smallest ball that will do meets the least of the part beside
        // the tool.
        let mut m = (way2 / self.safe).max(SMALL);
        if f > 0.0 {
            if sin * BIG < f {
                return false;
            }
            m = m.max(f / sin);
        }
        while m + c <= BIG {
            let ((mx, my, mz), most) = hold(m);
            if most - m <= ROOM * self.safe {
                let r = most + c;
                return Cutter::ball(2.0 * r)
                    .zip(look.at(p.a))
                    .is_some_and(|(ball, q)| !q.any_above(&ball, p.x + mx, my, mz - r));
            }
            m *= 1.5;
        }
        false
    }

    /// A radius at which the tool is free anywhere from `a` to `b`: by the
    /// drop, at the middle, of a tool that is wider by all the way aside.
    /// The tool at an angle `α` from there with its disc at `C` has that
    /// disc nowhere below `C cos α − f sin α`, so a point that holds it at
    /// `C` holds the wider tool at least as high as that.
    pub fn over(&self, look: &mut dyn Look, a: &Place, b: &Place, far: f64) -> f64 {
        let (c, f) = (self.corner, self.flat);
        let (s, k) = libm::sincos(0.5 * (b.a - a.a).abs().to_radians());
        let e = (far + c) * s + 0.5 * (b.x - a.x).abs();
        let q = look.at(0.5 * (a.a + b.a));
        let (Some(q), Some(wide)) = (q, Cutter::new(2.0 * (f + c + e), c)) else {
            return self.over_all(far);
        };
        match q.top_with(&wide, 0.5 * (a.x + b.x), 0.0, f64::NEG_INFINITY) {
            Some(t) => ((t + c + f * s) / k - self.up + self.stock).max(self.bottom),
            None => self.bottom,
        }
    }

    /// A radius at which the tool may go along X from `x0` to `x1`, at one
    /// angle, all the way ([`Between::over`] for each piece of it): not above
    /// the highest drop there by more than `spare`, unless that takes too
    /// many drops.
    pub fn along(&self, q: &SurfaceQuery, x0: f64, x1: f64, spare: f64) -> f64 {
        let mut look = Fixed(q);
        let (a, b) = (
            self.place(&mut look, x0, 0.0, 0.0),
            self.place(&mut look, x1, 0.0, 0.0),
        );
        let mut top = a.r.max(b.r);
        let mut high = top;
        let mut open = vec![(a, b, 0)];
        while let Some((a, b, level)) = open.pop() {
            let over = self.over(&mut look, &a, &b, 0.0);
            if over <= top + spare || level == self.levels + 6 {
                high = high.max(over);
                continue;
            }
            let mid = self.place(&mut look, 0.5 * (a.x + b.x), 0.0, 0.0);
            top = top.max(mid.r);
            open.push((mid, b, level + 1));
            open.push((a, mid, level + 1));
        }
        high.max(top)
    }

    /// A radius at which the tool may go from `a` to `b` without a change of
    /// radius, not below either place. `matters(lo, hi)`: whether it makes a
    /// difference where from `lo` to `hi` it is; when not, `hi` is given.
    pub fn level(
        &self,
        look: &mut dyn Look,
        a: Place,
        b: Place,
        far: f64,
        matters: &dyn Fn(f64, f64) -> bool,
    ) -> f64 {
        self.level_at(look, a, b, far, matters, 0)
    }

    fn level_at(
        &self,
        look: &mut dyn Look,
        a: Place,
        b: Place,
        far: f64,
        matters: &dyn Fn(f64, f64) -> bool,
        level: u32,
    ) -> f64 {
        let r = a.r.max(b.r);
        let (pa, pb) = (Place { r, ..a }, Place { r, ..b });
        let m = Move::new(&pa, &pb, far);
        if self.short(&m, far) || self.nothing_higher(look, &pa, &pb, &m, far) {
            return r;
        }
        // Nothing gets into a tool whose tip is over all that is around it
        // at both ends (argument 2).
        if let Some(disc) = Cutter::flat(2.0 * (self.flat + self.corner + m.across(far))) {
            let tops = [&a, &b].map(|p| {
                look.at(p.a).map_or(self.over_all(far), |q| {
                    q.top_with(&disc, p.x, 0.0, f64::NEG_INFINITY)
                        .map_or(self.bottom, |t| t + self.stock)
                })
            });
            let hi = tops[0].max(tops[1]).max(r) + m.sag;
            if !matters(r, hi) {
                return hi;
            }
        }
        if self.held(look, &pa, &pb, far) {
            return r;
        }
        if level == self.levels {
            return self.over(look, &a, &b, far).max(r);
        }
        let mid = self.place(look, 0.5 * (a.x + b.x), 0.5 * (a.a + b.a), far);
        let one = self.level_at(look, a, mid, far, matters, level + 1);
        one.max(self.level_at(look, mid, b, far, matters, level + 1))
    }
}

/// The radius of the part by X: no point of it is farther from the axis.
#[derive(Clone, Debug)]
pub(crate) struct Reach {
    x0: f64,
    w: f64,
    far: Vec<f64>,
}

impl Reach {
    /// From the part turned to equal angles all round: a point at radius `s`
    /// is at least `s·cos` of half a step high at one of them.
    pub fn new(qs: &[SurfaceQuery]) -> Reach {
        const BINS: usize = 512;
        let boxes = || qs.iter().flat_map(|q| q.boxes());
        let (x0, x1) = boxes().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), bx| {
            (a.min(bx.min.x()), b.max(bx.max.x()))
        });
        let mut out = Reach {
            x0,
            w: ((x1 - x0) / BINS as f64).max(1e-6),
            far: vec![0.0; BINS],
        };
        if x0 > x1 {
            return out;
        }
        for bx in boxes() {
            for i in out.bins(bx.min.x(), bx.max.x()) {
                out.far[i] = out.far[i].max(bx.max.z());
            }
        }
        let half = libm::cos(std::f64::consts::PI / qs.len().max(3) as f64);
        for f in &mut out.far {
            *f /= half;
        }
        out
    }

    /// The bins that hold `lo` to `hi`, with one more on either side.
    fn bins(&self, lo: f64, hi: f64) -> std::ops::Range<usize> {
        let n = self.far.len();
        let i = |x: f64| ((x - self.x0) / self.w).floor();
        let lo = (i(lo) - 1.0).clamp(0.0, n as f64) as usize;
        let hi = (i(hi) + 2.0).clamp(0.0, n as f64) as usize;
        lo.min(hi)..hi
    }

    /// The radius of the part from `lo` to `hi`.
    pub fn within(&self, lo: f64, hi: f64) -> f64 {
        self.far[self.bins(lo.min(hi), lo.max(hi))]
            .iter()
            .fold(0.0, |a, &b| a.max(b))
    }
}

/// Radius over the place along the way: a vertex of the path.
#[derive(Copy, Clone, Debug)]
pub(crate) struct Knot {
    pub at: Place,
    /// Not left out by [`thin`].
    pub keep: bool,
}

/// The path along `ways` from `start`, over the pieces that are not free:
/// a point between two such pieces is raised, and at the first and last of
/// them the path goes straight up and down. `keep(i)`: whether the end of
/// way `i` stays a point of the path.
pub(crate) fn lay(start: Place, ways: &[Way], keep: impl Fn(usize) -> bool) -> Vec<Knot> {
    let mut out = Vec::with_capacity(ways.len() + 1);
    for i in 0..=ways.len() {
        let at = if i == 0 { start } else { ways[i - 1].to };
        let before = if i == 0 { None } else { ways[i - 1].over };
        let after = ways.get(i).and_then(|w| w.over);
        let mut put = |r: f64, keep: bool| {
            let at = Place { r, ..at };
            out.push(Knot { at, keep });
        };
        // Not up and down by a rounding error.
        let up = |r: Option<f64>| r.filter(|r| *r > at.r + SAME);
        match (before.is_some(), after.is_some(), up(before), up(after)) {
            (true, true, a, b) => {
                let r = a.into_iter().chain(b).fold(at.r, f64::max);
                put(r, i == 0 || keep(i - 1));
            }
            (_, _, Some(a), _) => {
                put(a, true);
                put(at.r, true);
            }
            (_, _, _, Some(b)) => {
                put(at.r, true);
                put(b, true);
            }
            _ => put(at.r, i == 0 || i == ways.len() || keep(i - 1)),
        }
    }
    out
}

/// `knots` without those the path is within `off` of when they are left
/// out. X must go evenly with A between two knots that are kept. Every
/// point left out is within `off` of the new path, so the new path, a chord
/// as the old one, is nowhere lower than the old one by more.
pub(crate) fn thin(knots: &[Knot], off: f64) -> Vec<Place> {
    let Some(first) = knots.first() else {
        return Vec::new();
    };
    let along = |a: &Place, b: &Place| {
        if a.a == b.a {
            (b.x - a.x).abs()
        } else {
            (b.a - a.a).abs()
        }
    };
    let mut out = vec![first.at];
    let mut i = 0;
    while i + 1 < knots.len() {
        let from = knots[i].at;
        let (mut lo, mut hi) = (f64::NEG_INFINITY, f64::INFINITY);
        let mut last = i + 1;
        for (j, k) in knots.iter().enumerate().skip(i + 1) {
            let d = along(&from, &k.at);
            if d <= 0.0 {
                break;
            }
            let s = (k.at.r - from.r) / d;
            if s >= lo && s <= hi {
                last = j;
            }
            if k.keep {
                break;
            }
            lo = lo.max(s - off / d);
            hi = hi.min(s + off / d);
            if lo > hi {
                break;
            }
        }
        out.push(knots[last].at);
        i = last;
    }
    out
}

#[cfg(test)]
mod tests;
