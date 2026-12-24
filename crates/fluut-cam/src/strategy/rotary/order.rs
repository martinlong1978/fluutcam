// SPDX-License-Identifier: MIT OR Apache-2.0

//! The order and the direction of the cuts of one layer of `rotary_rough`
//! (D09 §5.1, #217).
//!
//! A layer is a set of cuts, each at one X over a range of A. Where the part
//! is round there is one whole turn at each X; where it reaches through the
//! layer there are several shorter ones. The set is given, and nothing here
//! changes it: only which cut is next, from which end, and by how many whole
//! turns its A is written further on.

use std::f64::consts::PI;

/// A cut: a turn of `span` degrees from `from` (0 to 360) at the X of index
/// `xi`.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) struct Cut {
    pub xi: usize,
    pub from: f64,
    pub span: f64,
}

/// A cut as it is made: from A `a0` to A `a1`, degrees.
#[derive(Copy, Clone, PartialEq, Debug)]
pub(super) struct Made {
    /// The index of the cut.
    pub cut: usize,
    pub a0: f64,
    pub a1: f64,
}

/// What the order has to keep to.
pub(super) struct Rules<'a> {
    pub xs: &'a [f64],
    /// The radius at which a turn between two cuts counts as a way, mm.
    pub radius: f64,
    /// The diameter of the tool.
    pub width: f64,
    /// The sense in which every cut turns A (+1 or −1); `None` for zigzag,
    /// where a cut may start at either end.
    pub sense: Option<f64>,
    /// A may go on turning as far as it takes: the axis has no limits and
    /// does not go back after the toolpath. Else A stays where `allowed`
    /// says that it can be (from, to).
    pub winds: bool,
    pub allowed: &'a dyn Fn(f64, f64) -> bool,
}

/// `cuts` in the order in which they are made, from the tool's place `at`
/// (X, A in degrees): the shortest of three ways.
///
/// - Always the nearest cut there is. So the cuts of one side of the part
///   are made X after X, before the tool turns to the other side.
/// - X after X, from the first or from the last, at each X the nearest cut.
///   That is shorter where the nearest one leaves some behind.
///
/// With one sense for every cut, a cut waits for those beside it at a lower
/// X: the material has to stay on the same side of the tool, else climb
/// cutting becomes conventional.
pub(super) fn order(cuts: &[Cut], rules: &Rules, at: (f64, f64)) -> Vec<Made> {
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); rules.xs.len()];
    for (i, c) in cuts.iter().enumerate() {
        rows[c.xi].push(i);
    }
    let mut ways = vec![
        rules.nearest_first(cuts, &rows, at),
        rules.row_by_row(cuts, &rows, at, &|i| i),
    ];
    if rules.sense.is_none() {
        let last = rows.len().saturating_sub(1);
        ways.push(rules.row_by_row(cuts, &rows, at, &|i| last - i));
    }
    let mut best = ways.swap_remove(0);
    for w in ways {
        if w.1 < best.1 - 1e-9 {
            best = w;
        }
    }
    best.0
}

impl Rules<'_> {
    /// The way of cutting `c` that starts nearest to A `a`: how far it is to
    /// turn there, and A at both ends.
    fn start(&self, c: &Cut, a: f64) -> (f64, f64, f64) {
        let mut best: Option<(f64, f64, f64)> = None;
        let senses: &[f64] = match self.sense {
            Some(s) if s < 0.0 => &[-1.0],
            Some(_) => &[1.0],
            None => &[1.0, -1.0],
        };
        for &s in senses {
            let ends = (c.from, c.from + c.span);
            let (p, q) = if s > 0.0 { ends } else { (ends.1, ends.0) };
            let mut try_turns = |k: f64| {
                let (p, q) = (p + 360.0 * k, q + 360.0 * k);
                let ok = self.winds || (self.allowed)(p.min(q), p.max(q));
                let turn = (p - a).abs();
                if ok && best.is_none_or(|b| turn < b.0) {
                    best = Some((turn, p, q));
                }
            };
            if self.winds {
                try_turns(((a - p) / 360.0).round());
            } else {
                // The least turned first.
                for k in [0.0, -1.0, 1.0, -2.0, 2.0] {
                    try_turns(k);
                }
            }
        }
        best.unwrap_or_else(|| {
            // Nothing is allowed: as it is, and the limits are reported.
            let ends = (c.from, c.from + c.span);
            let (p, q) = if self.sense.is_some_and(|s| s < 0.0) {
                (ends.1, ends.0)
            } else {
                ends
            };
            ((p - a).abs(), p, q)
        })
    }

    /// The way from `(x, a)` to the start of `c`, and A at the ends of `c`.
    fn way(&self, c: &Cut, (x, a): (f64, f64)) -> (f64, f64, f64) {
        let (turn, a0, a1) = self.start(c, a);
        let (dx, arc) = (self.xs[c.xi] - x, turn * PI / 180.0 * self.radius);
        ((dx * dx + arc * arc).sqrt(), a0, a1)
    }

    fn nearest_first(
        &self,
        cuts: &[Cut],
        rows: &[Vec<usize>],
        mut at: (f64, f64),
    ) -> (Vec<Made>, f64) {
        let mut rows = rows.to_vec();
        let (mut waits, after) = self.waits(cuts, &rows);
        let mut out = Vec::with_capacity(cuts.len());
        let mut total = 0.0;
        while out.len() < cuts.len() {
            // From the row at the tool's X outwards, while a row can still
            // hold a nearer one.
            let mid = self.xs.partition_point(|x| *x < at.0);
            let (mut lo, mut hi) = (mid, mid);
            let mut best: Option<(f64, usize, Made)> = None;
            loop {
                let below = (lo > 0).then(|| at.0 - self.xs[lo - 1]);
                let above = (hi < rows.len()).then(|| self.xs[hi] - at.0);
                let (row, off) = match (below, above) {
                    (Some(b), Some(a)) if b < a => (lo - 1, b),
                    (_, Some(a)) => (hi, a),
                    (Some(b), None) => (lo - 1, b),
                    (None, None) => break,
                };
                if best.is_some_and(|b| off >= b.0) {
                    break;
                }
                if row < lo {
                    lo = row;
                } else {
                    hi = row + 1;
                }
                for &i in rows[row].iter().filter(|&&i| waits[i] == 0) {
                    let (way, a0, a1) = self.way(&cuts[i], at);
                    if best.is_none_or(|b| way < b.0) {
                        best = Some((way, row, Made { cut: i, a0, a1 }));
                    }
                }
            }
            let Some((way, row, made)) = best else {
                // Not so: the first row that is left waits for nothing.
                debug_assert!(false, "cuts that wait for each other");
                return (out, f64::INFINITY);
            };
            rows[row].retain(|&i| i != made.cut);
            for &j in &after[made.cut] {
                waits[j] -= 1;
            }
            total += way;
            at = (self.xs[row], made.a1);
            out.push(made);
        }
        (out, total)
    }

    /// The rows one after the other, in the order `of`.
    fn row_by_row(
        &self,
        cuts: &[Cut],
        rows: &[Vec<usize>],
        mut at: (f64, f64),
        of: &dyn Fn(usize) -> usize,
    ) -> (Vec<Made>, f64) {
        let mut out = Vec::with_capacity(cuts.len());
        let mut total = 0.0;
        for k in 0..rows.len() {
            let mut row = rows[of(k)].clone();
            while !row.is_empty() {
                let mut best = (f64::INFINITY, 0, 0.0, 0.0);
                for (j, &i) in row.iter().enumerate() {
                    let (way, a0, a1) = self.way(&cuts[i], at);
                    if way < best.0 {
                        best = (way, j, a0, a1);
                    }
                }
                let (way, j, a0, a1) = best;
                let cut = row.remove(j);
                total += way;
                at = (self.xs[cuts[cut].xi], a1);
                out.push(Made { cut, a0, a1 });
            }
        }
        (out, total)
    }

    /// Per cut, how many others it waits for, and which ones wait for it.
    fn waits(&self, cuts: &[Cut], rows: &[Vec<usize>]) -> (Vec<usize>, Vec<Vec<usize>>) {
        let mut waits = vec![0; cuts.len()];
        let mut after = vec![Vec::new(); cuts.len()];
        if self.sense.is_none() {
            return (waits, after);
        }
        for (i, c) in cuts.iter().enumerate() {
            for xi in (0..c.xi).rev() {
                if self.xs[c.xi] - self.xs[xi] >= self.width {
                    break;
                }
                for &j in &rows[xi] {
                    if meet(c, &cuts[j]) {
                        waits[i] += 1;
                        after[j].push(i);
                    }
                }
            }
        }
        (waits, after)
    }
}

/// Whether two cuts have an angle in common.
fn meet(a: &Cut, b: &Cut) -> bool {
    let on = |p: &Cut, q: &Cut| (q.from - p.from).rem_euclid(360.0) <= p.span + 1e-9;
    on(a, b) || on(b, a)
}

#[cfg(test)]
mod tests;
