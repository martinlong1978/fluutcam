// SPDX-License-Identifier: MIT OR Apache-2.0

//! The material that earlier Setups at other angles left, seen from a new
//! work frame turned about X (D08 §7, CH-15, #106).
//!
//! A layered stock is thin in one direction only: a slope is a staircase in
//! it. So a stock turned by 45° is not sliced again. It keeps the stock of
//! each earlier Setup as that Setup left it, and answers each question about
//! a range of heights from there.
//!
//! X is cut into strips: the columns of the top map, cut again at the walls
//! across X. In a strip the material of a Setup is a set of rectangles in
//! (y, z), or wedges round the axis for a rotary Setup. Turned, each gives
//! the exact range of y it covers between two heights. The material of the
//! new Setup lies in the stock that **every** earlier Setup left, so the
//! ranges of the Setups are intersected.
//!
//! - **Never smaller than the material.** A strip holds all the material at
//!   any X in it, and every rounding is outward.
//! - **How much larger.** A strip is at most a cell of the top map wide, so a
//!   point of the answer is within a cell, along X, of a point of the stock
//!   each Setup left. Faces along X and faces across X are where they were
//!   cut, to [`STEP`].
//! - **No growth along a chain.** Each Setup's stock is turned once, from
//!   its own frame.

use super::{Key, LayeredStock, StockFrame, TopMap, sin_cos_deg};
use crate::region::{Loop2, Region2, Vertex};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::sync::{Arc, Mutex};

/// Ends of ranges are rounded outward to multiples of this, mm. It is well
/// above the shortest edge the region operations take.
const STEP: f64 = 1.0 / 8192.0;

/// A strip ends this far past a wall across X, on the side of the air, mm.
const PAST: f64 = 1e-5;

/// Strips closer than this to a wall's own end are joined to it, mm.
const NARROW: f64 = 1e-3;

/// Shortest wall across X that ends a strip, mm.
const MIN_WALL: f64 = 0.5;

/// The most walls across X that end strips, the longest first: the
/// staircase of a region cut by the map's cells must not multiply them.
const MAX_WALLS: usize = 512;

/// Several Setups' ranges are intersected over slices at most this high, mm:
/// material that each leaves at another height of a slice counts.
const SLICE: f64 = 0.5;

/// Chords of arcs stand off them by at most this, mm.
const CHORD: f64 = 0.005;

/// How far the block round the material reaches past it, mm. Cuts are taken
/// out of the block, and its sides must not lie on the material's.
const ROOM: f64 = 1.0;

/// The most answers kept.
const MEMO: usize = 64;

/// The stock an earlier Setup left, in its own frame, and the turn in
/// degrees from there to this frame.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Source {
    pub stock: Arc<LayeredStock>,
    pub turn: f64,
}

impl Source {
    pub fn new(stock: Arc<LayeredStock>, turn: f64) -> Source {
        // Sums of angles come back to exact quarter turns.
        let q = (turn / 90.0).round() * 90.0;
        let turn = if (turn - q).abs() < 1e-9 { q } else { turn };
        Source {
            stock,
            turn: turn.rem_euclid(360.0),
        }
    }

    pub fn turned(&self, by: f64) -> Source {
        Source::new(self.stock.clone(), self.turn + by)
    }
}

/// Whether a turn of `deg` degrees is a multiple of 90°.
pub(super) fn is_quarter(deg: f64) -> bool {
    let (s, c) = sin_cos_deg(deg);
    s == 0.0 || c == 0.0
}

/// A range of numbers, lower end first.
type Range = (f64, f64);

/// The corners of a convex piece as (y, z).
type Quad = [(f64, f64); 4];

/// The pieces of one source, by strip.
#[derive(Clone, Debug, PartialEq)]
struct Pieces {
    sin: f64,
    cos: f64,
    /// Strip `k` has the pieces `start[k]..start[k + 1]`.
    start: Vec<u32>,
    shape: Shape,
}

#[derive(Clone, Debug, PartialEq)]
enum Shape {
    /// `[y0, y1, z0, z1]` in the source's frame.
    Boxes(Vec<[f64; 4]>),
    /// The wedge of row `j` of a cylindrical map, `dy` radians wide from
    /// `y0`, and its radius.
    Wedges {
        y0: f64,
        dy: f64,
        rows: Vec<(u32, f32)>,
    },
}

impl Pieces {
    /// Piece `i` in the new frame.
    fn quad(&self, i: usize) -> Quad {
        let rot = |y: f64, z: f64| (y * self.cos - z * self.sin, y * self.sin + z * self.cos);
        match &self.shape {
            Shape::Boxes(b) => {
                let [y0, y1, z0, z1] = b[i];
                [rot(y0, z0), rot(y1, z0), rot(y1, z1), rot(y0, z1)]
            }
            Shape::Wedges { y0, dy, rows } => {
                let (j, v) = (f64::from(rows[i].0), f64::from(rows[i].1));
                let (a, b) = (y0 + j * dy, y0 + (j + 1.0) * dy);
                wedge(a, b, v).map(|(y, z)| rot(y, z))
            }
        }
    }

    fn strip(&self, k: usize) -> std::ops::Range<usize> {
        self.start[k] as usize..self.start[k + 1] as usize
    }
}

/// A quad round the wedge of a cylinder of radius `v` from θ = `a` to `b`,
/// with θ to (y, z) = ρ (sin θ, cos θ).
pub(super) fn wedge(a: f64, b: f64, v: f64) -> Quad {
    let at = |t: f64, r: f64| {
        let (s, c) = libm::sincos(t);
        (r * s, r * c)
    };
    // The middle corner reaches past the arc.
    let mid = v / libm::cos(0.5 * (b - a));
    [(0.0, 0.0), at(a, v), at(0.5 * (a + b), mid), at(b, v)]
}

/// The turned stocks of the earlier Setups.
#[derive(Debug)]
pub(super) struct Prisms {
    /// The ends of the strips, ascending.
    xs: Vec<f64>,
    /// The column of the map each strip lies in.
    column: Vec<usize>,
    sources: Vec<Pieces>,
    /// The box of the material in Y and Z.
    pub y: Range,
    pub z: Range,
    /// The grid of the first Setup's map along X: start, cell, count.
    grid: (f64, f64, usize),
    memo: Mutex<Vec<(u64, u64, Region2)>>,
}

impl PartialEq for Prisms {
    fn eq(&self, o: &Prisms) -> bool {
        self.xs == o.xs && self.sources == o.sources
    }
}

impl Prisms {
    /// `None` when there is no material.
    pub fn new(sources: &[Source]) -> Option<Prisms> {
        let maps: Vec<TopMap> = sources
            .iter()
            .map(|s| s.stock.map_or_outline())
            .collect::<Option<_>>()?;
        let first = maps.first()?;
        let (x0, dx) = (first.x0, first.dx);
        let nx = maps.iter().map(|m| m.nx).max()?;
        let xs = strip_ends(sources, (x0, dx, nx));
        let column: Vec<usize> = xs
            .windows(2)
            .map(|w| ((0.5 * (w[0] + w[1]) - x0) / dx).floor().max(0.0) as usize)
            .map(|i| i.min(nx - 1))
            .collect();
        let pieces: Vec<Pieces> = sources
            .iter()
            .zip(&maps)
            .map(|(s, m)| pieces(s, m, &xs))
            .collect();
        let full = (f64::NEG_INFINITY, f64::INFINITY);
        let (mut y, mut z) = (full, full);
        for (p, s) in pieces.iter().zip(sources) {
            let (mut a, mut b) = extent(p)?;
            if s.stock.frame == StockFrame::Cylindrical {
                // The corners of the wedges reach past the round.
                let r = s.stock.top();
                a = (a.0.max(-r), a.1.min(r));
                b = (b.0.max(-r), b.1.min(r));
            }
            y = (y.0.max(a.0), y.1.min(a.1));
            z = (z.0.max(b.0), z.1.min(b.1));
        }
        (y.0 < y.1 && z.0 < z.1).then(|| Prisms {
            xs,
            column,
            sources: pieces,
            y,
            z,
            grid: (x0, dx, nx),
            memo: Mutex::default(),
        })
    }

    /// The block round the material that a stock's own cuts are taken from.
    pub fn block(&self) -> Region2 {
        let (a, b) = (self.xs[0], self.xs[self.xs.len() - 1]);
        Region2::rect(a - ROOM, self.y.0 - ROOM, b + ROOM, self.y.1 + ROOM)
    }

    /// The material between the heights `lo` and `hi` in the region `r` of a
    /// stock's layers.
    pub fn within(&self, r: &Region2, lo: f64, hi: f64) -> Region2 {
        if r.is_empty() {
            return Region2::empty();
        }
        let all = self.between(lo, hi);
        if all.is_empty() || *r == self.block() {
            all
        } else {
            all.intersect(r)
        }
    }

    /// The material between the heights `lo` and `hi`, or at `lo` when they
    /// are equal.
    pub fn between(&self, lo: f64, hi: f64) -> Region2 {
        let level = lo == hi;
        let (lo, hi) = if level {
            (lo, hi)
        } else {
            (lo.max(self.z.0), hi.min(self.z.1))
        };
        if lo > hi || (lo == hi && !level) {
            return Region2::empty();
        }
        let key = (lo.to_bits(), hi.to_bits());
        if let Ok(memo) = self.memo.lock()
            && let Some((.., r)) = memo.iter().find(|m| (m.0, m.1) == key)
        {
            return r.clone();
        }
        let n = if self.sources.len() > 1 {
            ((hi - lo) / SLICE).ceil().max(1.0) as usize
        } else {
            1
        };
        let h = (hi - lo) / n as f64;
        let rows: Vec<Vec<Range>> = (0..self.column.len())
            .into_par_iter()
            .map(|k| {
                let mut all = Vec::new();
                for i in 0..n {
                    let a = lo + i as f64 * h;
                    let b = if i + 1 == n { hi } else { a + h };
                    all.extend(self.ranges(k, a, b));
                }
                merged(all)
            })
            .collect();
        let r = region_of(&self.xs, &rows);
        if let Ok(mut memo) = self.memo.lock() {
            if memo.len() >= MEMO {
                memo.remove(0);
            }
            memo.push((key.0, key.1, r.clone()));
        }
        r
    }

    /// The ranges of Y in strip `k` where every source has material between
    /// `a` and `b`.
    fn ranges(&self, k: usize, a: f64, b: f64) -> Vec<Range> {
        let mut out: Option<Vec<Range>> = None;
        for p in &self.sources {
            let r = merged(
                p.strip(k)
                    .filter_map(|i| {
                        let q = p.quad(i).map(|(y, z)| (z, y));
                        let (z0, z1) = span(&q, |c| c.0);
                        let meets = if a < b {
                            z1 > a && z0 < b
                        } else {
                            z1 >= a && z0 <= a
                        };
                        meets.then(|| range_in(&q, a, b)).flatten()
                    })
                    .map(|(y0, y1)| ((y0 / STEP).floor() * STEP, (y1 / STEP).ceil() * STEP))
                    .collect(),
            );
            let both = match out {
                None => r,
                Some(o) => common(&o, &r),
            };
            if both.is_empty() {
                return both;
            }
            out = Some(both);
        }
        out.unwrap_or_default()
    }

    /// The highest material over the cells of a map in this frame.
    pub fn top_map(&self) -> TopMap {
        let (x0, g, nx) = self.grid;
        let ny = super::map::count(self.y.1 - self.y.0, g);
        let y0 = self.y.0 - 1.5 * g;
        // The strips of a column follow one another.
        let mut strips = vec![0..0; nx];
        for (k, &i) in self.column.iter().enumerate() {
            if strips[i].is_empty() {
                strips[i] = k..k + 1;
            } else {
                strips[i].end = k + 1;
            }
        }
        let columns: Vec<Vec<f32>> = strips
            .par_iter()
            .map(|ks| {
                let mut least = vec![f32::INFINITY; ny];
                for p in &self.sources {
                    let mut col = vec![f32::NEG_INFINITY; ny];
                    for i in ks.clone().flat_map(|k| p.strip(k)) {
                        let q = p.quad(i);
                        let (a, b) = span(&q, |c| c.0);
                        let j0 = (((a - y0) / g).floor().max(0.0) as usize).min(ny);
                        let j1 = ((((b - y0) / g).floor() + 1.0).max(0.0) as usize).min(ny);
                        for (j, v) in col.iter_mut().enumerate().take(j1).skip(j0) {
                            let (c0, c1) = (y0 + j as f64 * g, y0 + (j + 1) as f64 * g);
                            if let Some((_, z)) = range_in(&q, c0, c1) {
                                *v = v.max(super::map::up(z.min(self.z.1)));
                            }
                        }
                    }
                    for (l, v) in least.iter_mut().zip(&col) {
                        *l = l.min(*v);
                    }
                }
                least
            })
            .collect();
        let mut cells = vec![f32::NEG_INFINITY; nx * ny];
        for (i, col) in columns.iter().enumerate() {
            for (j, v) in col.iter().enumerate() {
                cells[j * nx + i] = *v;
            }
        }
        TopMap::with_holes((x0, y0), g, (nx, ny), cells)
    }
}

/// The least and greatest value of `f` over the corners of `q`.
fn span(q: &Quad, f: impl Fn(&(f64, f64)) -> f64) -> Range {
    q.iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| {
            let v = f(c);
            (a.min(v), b.max(v))
        })
}

/// The range of the second coordinate of the convex quad `q` where the first
/// is in `lo..=hi`: at its corners there, and where its edges cross the ends.
fn range_in(q: &Quad, lo: f64, hi: f64) -> Option<Range> {
    let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
    let mut add = |v: f64| {
        a = a.min(v);
        b = b.max(v);
    };
    for i in 0..4 {
        let (p, r) = (q[i], q[(i + 1) % 4]);
        if p.0 >= lo && p.0 <= hi {
            add(p.1);
        }
        for end in [lo, hi] {
            if (p.0 < end) != (r.0 < end) {
                add(p.1 + (end - p.0) / (r.0 - p.0) * (r.1 - p.1));
            }
        }
    }
    (a <= b).then_some((a, b))
}

/// The box of the turned pieces in Y and in Z.
fn extent(p: &Pieces) -> Option<(Range, Range)> {
    let none = (f64::INFINITY, f64::NEG_INFINITY);
    let n = *p.start.last()? as usize;
    let grow = |a: Range, b: Range| (a.0.min(b.0), a.1.max(b.1));
    let (y, z) = (0..n)
        .into_par_iter()
        .map(|i| {
            let q = p.quad(i);
            (span(&q, |c| c.0), span(&q, |c| c.1))
        })
        .reduce(|| (none, none), |a, b| (grow(a.0, b.0), grow(a.1, b.1)));
    (y.0 <= y.1).then_some((y, z))
}

/// Sorted, disjoint ranges with the same union; ranges with no length are
/// left out.
fn merged(mut r: Vec<Range>) -> Vec<Range> {
    r.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut out: Vec<Range> = Vec::with_capacity(r.len().min(8));
    for (a, b) in r {
        match out.last_mut() {
            Some(l) if a <= l.1 => l.1 = l.1.max(b),
            _ => out.push((a, b)),
        }
    }
    out.retain(|(a, b)| a < b);
    out
}

/// The intersection of two sets of sorted, disjoint ranges.
fn common(a: &[Range], b: &[Range]) -> Vec<Range> {
    let (mut i, mut j) = (0, 0);
    let mut out = Vec::new();
    while i < a.len() && j < b.len() {
        let (lo, hi) = (a[i].0.max(b[j].0), a[i].1.min(b[j].1));
        if lo < hi {
            out.push((lo, hi));
        }
        if a[i].1 < b[j].1 {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// The ends of the strips: the columns `(start, cell, count)` of the map, and
/// the walls across X of the sources' regions.
fn strip_ends(sources: &[Source], (x0, dx, nx): (f64, f64, usize)) -> Vec<f64> {
    // (length, x) of the walls, each a little past the material.
    let mut walls: Vec<Range> = Vec::new();
    for s in sources {
        // Across X a cylindrical region is in radians.
        let scale = match s.stock.frame {
            StockFrame::Planar => 1.0,
            StockFrame::Cylindrical => s.stock.top(),
        };
        for r in s.stock.levels.values() {
            for e in r.segs() {
                let (d, len) = (e.b.x() - e.a.x(), (e.b.y() - e.a.y()) * scale);
                if e.bulge == 0.0 && d.abs() < 1e-7 && len.abs() >= MIN_WALL {
                    // Material lies to the left of an edge.
                    let x = if len > 0.0 {
                        e.a.x().max(e.b.x()) + PAST
                    } else {
                        e.a.x().min(e.b.x()) - PAST
                    };
                    walls.push((len.abs(), x));
                }
            }
        }
    }
    walls.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.total_cmp(&b.1)));
    let mut ends: Vec<f64> = Vec::new();
    let end = x0 + nx as f64 * dx;
    for (_, x) in walls {
        if ends.len() >= MAX_WALLS {
            break;
        }
        if x > x0 && x < end && ends.iter().all(|e| (e - x).abs() > NARROW) {
            ends.push(x);
        }
    }
    let n = ends.len();
    for i in 0..=nx {
        let x = x0 + i as f64 * dx;
        if ends[..n].iter().all(|e| (e - x).abs() > NARROW) {
            ends.push(x);
        }
    }
    ends.sort_by(f64::total_cmp);
    ends
}

/// For each strip, the ranges of Y that `r` covers at any X inside it. Arcs
/// become chords, and `CHORD` round them is covered.
fn covered(r: &Region2, xs: &[f64], chord: f64) -> Vec<Vec<Range>> {
    let n = xs.len() - 1;
    let mut out: Vec<Vec<Range>> = vec![Vec::new(); n];
    // Per strip, where the boundary crosses just inside its left end: y and
    // whether the material starts there.
    let mut crossings: Vec<Vec<(f64, i32)>> = vec![Vec::new(); n];
    for s in r.segs() {
        let (m, pad) = match s.arc() {
            None => (1, 0.0),
            Some(g) => {
                let most = 2.0 * libm::acos((1.0 - chord / g.radius).clamp(0.0, 1.0));
                let m = (g.sweep.abs() / most.max(1e-3)).ceil().max(1.0) as usize;
                (m, 1.5 * chord)
            }
        };
        let at = |i: usize| match i {
            0 => s.a,
            i if i == m => s.b,
            i => s.point_at(i as f64 / m as f64),
        };
        for i in 0..m {
            let (a, b) = (at(i), at(i + 1));
            let (lo, hi) = (a.x().min(b.x()), a.x().max(b.x()));
            let y_at = |x: f64| {
                let t = ((x - a.x()) / (b.x() - a.x())).clamp(0.0, 1.0);
                a.y() + t * (b.y() - a.y())
            };
            // Strips that the chord, grown by `pad`, reaches into.
            let first = xs.partition_point(|x| *x <= lo - pad).saturating_sub(1);
            for k in first..n {
                if xs[k] >= hi + pad {
                    break;
                }
                if xs[k + 1] <= lo - pad {
                    continue;
                }
                let (y0, y1) = if lo == hi {
                    (a.y(), b.y())
                } else {
                    (y_at(xs[k] - pad), y_at(xs[k + 1] + pad))
                };
                out[k].push((y0.min(y1) - pad, y0.max(y1) + pad));
            }
            for k in xs.partition_point(|x| *x < lo)..n {
                if xs[k] >= hi {
                    break;
                }
                crossings[k].push((y_at(xs[k]), if a.x() < b.x() { 1 } else { -1 }));
            }
        }
    }
    for (o, mut c) in out.iter_mut().zip(crossings) {
        c.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (mut depth, mut from) = (0, 0.0);
        for (y, d) in c {
            if depth == 0 {
                from = y;
            }
            depth += d;
            if depth == 0 {
                o.push((from, y));
            }
        }
        *o = merged(std::mem::take(o));
    }
    out
}

/// The material of a source, strip by strip: its layers, cut down to its map.
fn pieces(s: &Source, m: &TopMap, xs: &[f64]) -> Pieces {
    let (sin, cos) = sin_cos_deg(s.turn);
    let n = xs.len() - 1;
    let stock = &s.stock;
    let round = stock.frame == StockFrame::Cylindrical;
    let chord = if round {
        CHORD / stock.top().max(1.0)
    } else {
        CHORD
    };
    // (bottom, top, ranges by strip) of each slab, from the bottom up.
    let mut slabs: Vec<(f64, f64, Vec<Vec<Range>>)> = Vec::new();
    let mut lo = stock.bottom;
    let mut last: Option<&Region2> = None;
    for (Key(k), r) in &stock.levels {
        // Slabs with one region are one.
        if last == Some(r)
            && let Some(l) = slabs.last_mut()
        {
            l.1 = *k;
        } else if !r.is_empty() {
            slabs.push((lo, *k, covered(r, xs, chord)));
        }
        last = (!r.is_empty()).then_some(r);
        lo = *k;
    }
    // The columns of the map that strip `k` reaches into: one, but for a
    // stock made without a map.
    let column = |k: usize| {
        let at = |x: f64| (x - m.x0) / m.dx;
        let a = (at(xs[k]) + 1e-6).floor();
        let b = (at(xs[k + 1]) - 1e-6).ceil();
        (a >= 0.0 && b <= m.nx as f64).then_some(a as usize..b as usize)
    };
    let cell = |i: &Option<std::ops::Range<usize>>, j: f64| match i {
        Some(i) if j >= 0.0 && j < m.ny as f64 => {
            let row = j as usize * m.nx;
            i.clone()
                .map(|i| m.levels[0][row + i])
                .fold(f32::NEG_INFINITY, f32::max)
        }
        // Outside the map only the layers know.
        _ => f32::INFINITY,
    };
    let mut start = vec![0u32];
    let shape = if round {
        let by_strip: Vec<Vec<(u32, f32)>> = (0..n)
            .into_par_iter()
            .map(|k| {
                let i = column(k);
                (0..m.ny)
                    .filter_map(|j| {
                        let (a, b) = (m.y0 + j as f64 * m.dy, m.y0 + (j + 1) as f64 * m.dy);
                        // Rows below θ = 0 are also those below 2π.
                        let meets = |r: &Range| {
                            (r.0 <= b && r.1 >= a) || (r.0 <= b + TAU && r.1 >= a + TAU)
                        };
                        let top = slabs.iter().rev().find(|(.., r)| r[k].iter().any(meets))?.1;
                        let v = cell(&i, j as f64).min(super::map::up(top));
                        (v > 0.0).then_some((j as u32, v))
                    })
                    .collect()
            })
            .collect();
        let mut rows = Vec::new();
        for s in by_strip {
            rows.extend(s);
            start.push(rows.len() as u32);
        }
        Shape::Wedges {
            y0: m.y0,
            dy: m.dy,
            rows,
        }
    } else {
        let by_strip: Vec<Vec<[f64; 4]>> = (0..n)
            .into_par_iter()
            .map(|k| {
                let i = column(k);
                let mut out: Vec<[f64; 4]> = Vec::new();
                for (z0, z1, ranges) in &slabs {
                    let floor = super::map::up(*z0);
                    for &(p, q) in &ranges[k] {
                        let j0 = ((p - m.y0) / m.dy).floor();
                        let j1 = ((q - m.y0) / m.dy).floor();
                        let mut run: Option<[f64; 4]> = None;
                        let mut j = j0;
                        while j <= j1 {
                            let v = cell(&i, j);
                            // As in the queries, a cell cut to the slab's
                            // floor has nothing in the slab.
                            let top = (v > floor).then(|| f64::from(v).min(*z1));
                            let a = if j == j0 { p } else { m.y0 + j * m.dy };
                            let b = if j == j1 { q } else { m.y0 + (j + 1.0) * m.dy };
                            match (&mut run, top) {
                                (Some(r), Some(t)) if r[3] == t => r[1] = b,
                                (r, t) => {
                                    out.extend(r.take());
                                    *r = t.map(|t| [a, b, *z0, t]);
                                }
                            }
                            j += 1.0;
                        }
                        out.extend(run);
                    }
                }
                out
            })
            .collect();
        let mut boxes = Vec::new();
        for s in by_strip {
            boxes.extend(s);
            start.push(boxes.len() as u32);
        }
        Shape::Boxes(boxes)
    };
    Pieces {
        sin,
        cos,
        start,
        shape,
    }
}

/// The region of the rectangles `rows[k]` × the strip from `xs[k]` to
/// `xs[k + 1]`.
fn region_of(xs: &[f64], rows: &[Vec<Range>]) -> Region2 {
    /// A corner: the strip end and the bits of Y, in an order that does not
    /// depend on them.
    type Corner = (usize, u64);
    let mut out: BTreeMap<Corner, Vec<Corner>> = BTreeMap::new();
    let y = |c: Corner| f64::from_bits(c.1);
    // −0 and 0 are one corner.
    let bits = |v: f64| (v + 0.0).to_bits();
    let none: Vec<Range> = Vec::new();
    // Strips with the same ranges are one.
    let mut from = 0;
    let mut left: &Vec<Range> = &none;
    for k in 0..=rows.len() {
        let right = rows.get(k).unwrap_or(&none);
        if k > 0 && k < rows.len() && right == left {
            continue;
        }
        // The rectangles that end here: their floors run on, their tops back.
        for &(a, b) in left {
            out.entry((from, bits(a))).or_default().push((k, bits(a)));
            out.entry((k, bits(b))).or_default().push((from, bits(b)));
        }
        let mut ys: Vec<f64> = left.iter().chain(right).flat_map(|r| [r.0, r.1]).collect();
        ys.sort_by(f64::total_cmp);
        ys.dedup();
        let has = |r: &[Range], a: f64, b: f64| r.iter().any(|s| s.0 <= a && s.1 >= b);
        for w in ys.windows(2) {
            let (lo, hi) = ((k, bits(w[0])), (k, bits(w[1])));
            match (has(left, w[0], w[1]), has(right, w[0], w[1])) {
                (true, false) => out.entry(lo).or_default().push(hi),
                (false, true) => out.entry(hi).or_default().push(lo),
                _ => {}
            }
        }
        from = k;
        left = right;
    }
    let dir = |a: Corner, b: Corner| {
        let d = b.0 as f64 - a.0 as f64;
        (d, if d == 0.0 { y(b) - y(a) } else { 0.0 })
    };
    let mut region = Region2::empty();
    while let Some((&start, _)) = out.iter().next() {
        let mut pts = vec![start];
        let mut cur = start;
        let mut heading: Option<(f64, f64)> = None;
        while let Some(nexts) = out.get_mut(&cur) {
            // At a corner shared by two pieces, turn left: they stay apart.
            let pick = match heading {
                Some(h) if nexts.len() > 1 => nexts
                    .iter()
                    .position(|&n| {
                        let d = dir(cur, n);
                        h.0 * d.1 - h.1 * d.0 > 0.0
                    })
                    .unwrap_or(0),
                _ => 0,
            };
            let next = nexts.swap_remove(pick);
            if nexts.is_empty() {
                out.remove(&cur);
            }
            heading = Some(dir(cur, next));
            if next == start {
                break;
            }
            pts.push(next);
            cur = next;
        }
        let n = pts.len();
        let verts: Vec<Vertex> = (0..n)
            .filter(|&i| {
                let (p, q, r) = (pts[(i + n - 1) % n], pts[i], pts[(i + 1) % n]);
                // Not along a straight run.
                !(p.0 == q.0 && q.0 == r.0 || p.1 == q.1 && q.1 == r.1)
            })
            .map(|i| Vertex::new(xs[pts[i].0], y(pts[i]), 0.0))
            .collect();
        if verts.len() > 3 {
            region.loops.push(Loop2 { verts });
        }
    }
    region
}

impl LayeredStock {
    /// The top map, or for a stock made without one a map of its outline.
    fn map_or_outline(&self) -> Option<TopMap> {
        if let Some(m) = &self.map {
            return Some(m.clone());
        }
        let r = self.layers_above(f64::NEG_INFINITY);
        if r.is_empty() {
            return None;
        }
        let (a, b) = r.bbox();
        Some(match self.frame {
            StockFrame::Planar => TopMap::planar(a.x(), a.y(), b.x(), b.y(), self.top()),
            StockFrame::Cylindrical => TopMap::cylindrical(self.top(), a.x(), b.x()),
        })
    }
}
