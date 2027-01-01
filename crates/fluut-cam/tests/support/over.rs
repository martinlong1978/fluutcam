// SPDX-License-Identifier: MIT OR Apache-2.0

//! How far past the edge of picked faces a tool has to go to reach all of
//! them, on a part of prisms: counted on a grid of points, which knows nothing
//! of the regions of the crate.

#![allow(dead_code)]

use super::cam::Stock;
use super::prisms::Prisms;

/// Points `H` apart, to say where the tool may go and what it reaches.
pub struct Grid {
    r: f64,
    lo: [f64; 2],
    n: [usize; 2],
    /// How far each point is out of the picked faces, less than 0 over them.
    pub out: Vec<f64>,
}

pub const H: f64 = 0.5;

impl Grid {
    pub fn new(stock: &Stock, part: &Prisms, picked: &[usize], r: f64) -> Grid {
        let lo = [0, 1].map(|k| stock.min[k] - 2.0 * r + 0.013);
        let n = [0, 1].map(|k| ((stock.max[k] + 2.0 * r - lo[k]) / H) as usize + 1);
        let mut g = Grid {
            r,
            lo,
            n,
            out: Vec::new(),
        };
        let over: Vec<bool> = (0..n[0] * n[1])
            .map(|k| {
                let p = g.at(k);
                picked
                    .iter()
                    .any(|&i| part.0[i].distance(p[0], p[1]) <= 0.0)
            })
            .collect();
        // The nearest point of the other kind, half a step off the edge.
        let edge: Vec<usize> = (0..over.len())
            .filter(|&k| {
                let (i, j) = (k % n[0], k / n[0]);
                let mut beside = vec![];
                beside.extend((i > 0).then(|| k - 1));
                beside.extend((i + 1 < n[0]).then_some(k + 1));
                beside.extend((j > 0).then(|| k - n[0]));
                beside.extend((j + 1 < n[1]).then_some(k + n[0]));
                beside.into_iter().any(|b| over[b] != over[k])
            })
            .collect();
        g.out = (0..over.len())
            .map(|k| {
                let p = g.at(k);
                let far = (edge.iter().filter(|&&e| over[e] != over[k]))
                    .map(|&e| dist(p, g.at(e)))
                    .fold(f64::INFINITY, f64::min);
                if over[k] {
                    0.5 * H - far
                } else {
                    far - 0.5 * H
                }
            })
            .collect();
        g
    }

    pub fn at(&self, k: usize) -> [f64; 2] {
        [k % self.n[0], k / self.n[0]]
            .into_iter()
            .zip(self.lo)
            .map(|(i, lo)| lo + i as f64 * H)
            .collect::<Vec<_>>()
            .try_into()
            .unwrap()
    }

    /// The points within `r` of `p`.
    pub fn near(&self, p: [f64; 2], r: f64) -> impl Iterator<Item = usize> + '_ {
        let span = [0, 1].map(|k| {
            let a = ((p[k] - r - self.lo[k]) / H).ceil().max(0.0) as usize;
            let b = ((p[k] + r - self.lo[k]) / H).floor().max(-1.0) + 1.0;
            a..(b as usize).min(self.n[k])
        });
        let [x, y] = span;
        y.flat_map(move |j| x.clone().map(move |i| j * self.n[0] + i))
            .filter(move |&k| dist(self.at(k), p) <= r)
    }

    /// For each point over the faces, how far out of them the tool centre has
    /// to go to cut there at the height `z`; `None` where it cannot. The
    /// tool keeps `clear` more than its radius off the walls and reaches
    /// `short` less far than its radius.
    pub fn needed(&self, part: &Prisms, z: f64, clear: f64, short: f64) -> Vec<Option<f64>> {
        let mut best = vec![None::<f64>; self.out.len()];
        for k in 0..self.out.len() {
            let p = self.at(k);
            let blocked = (part.0.iter())
                .any(|b| b.top > z + 1e-3 && b.distance(p[0], p[1]) < self.r + clear);
            if blocked || self.out[k] > self.r {
                continue;
            }
            for q in self.near(p, self.r - short) {
                if self.out[q] < 0.0 {
                    best[q] = Some(best[q].map_or(self.out[k], |b| b.min(self.out[k])));
                }
            }
        }
        best
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    libm::hypot(a[0] - b[0], a[1] - b[1])
}
