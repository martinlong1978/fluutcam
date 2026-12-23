// SPDX-License-Identifier: MIT OR Apache-2.0

//! The gouge check of a rotary Setup in four quarter views (#45), run with
//! the check along the radius (#77).
//!
//! View `k` is the final and start stock turned `k` quarter turns
//! ([`TriDexel::turned_quarter`]) and the part turned the same way
//! ([`TurnedPart::turned`] by `k`·90°), seen from above. Each view checks
//! the Z rays whose stock surface lies within 45° of its Z axis
//! (`top ≥ |y|`), so the four views share the stock out between them. A
//! Z ray is a gouge when its stock is inside the part by more than the
//! threshold along the radius, between the stock's and the part's points on
//! the ray, and so is it at the ring of that radius round the ray.
//!
//! The views see the whole floor of a slot that faces one of them
//! squarely, beside its walls too, where no line from the axis reaches.

use super::{RING, SAGITTA, TurnedPart, radius};
use crate::dexel::TriDexel;
use crate::run::{Check, Finding, Simulation};
use crate::sim::ray_range;
use crate::verify::quarter;
use glam::DVec3;
use rayon::prelude::*;
use std::f64::consts::{FRAC_PI_2, TAU};

/// The rows of Z rays of the four views of stock `d`.
pub(crate) fn rows(d: &TriDexel) -> u64 {
    2 * (d.grids[2].nv + d.grids[0].nv) as u64
}

/// The box `[lo, hi]` turned `k` quarter turns.
fn quarter_box(lo: DVec3, hi: DVec3, k: usize) -> (DVec3, DVec3) {
    (0..k % 4).fold((lo, hi), |(lo, hi), _| {
        (DVec3::new(lo.x, -hi.z, lo.y), DVec3::new(hi.x, -lo.z, hi.y))
    })
}

/// A gouged Z ray of view `k`, in the view's frame.
#[derive(Copy, Clone, Debug)]
struct Gouge {
    i: usize,
    j: usize,
    part: f64,
    top: f64,
    depth: f64,
}

/// The gouges the four quarter views find, as findings in the stock frame;
/// one call of `stop` per row of Z rays ([`rows`]).
pub(crate) fn gouges(
    sim: &Simulation,
    part: &dyn TurnedPart,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Finding>> {
    let mut fin = sim.stock_final().clone();
    let mut init = sim.stock_initial().clone();
    let limit = tol * (1.0 + SAGITTA);
    let mut out = Vec::new();
    for k in 0..4 {
        if k > 0 {
            fin = fin.turned_quarter();
            init = init.turned_quarter();
        }
        let turned = part.turned(k as f64 * FRAC_PI_2);
        let g = view(&fin, &init, turned.as_ref(), limit, stop)?;
        out.extend(attribute(sim, &fin, k, &g, limit));
    }
    Some(out)
}

/// The gouged Z rays of one view.
fn view(
    fin: &TriDexel,
    init: &TriDexel,
    part: &dyn crate::verify::Part,
    limit: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<Vec<Gouge>> {
    let g = &fin.grids[2];
    let g0 = &init.grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, fin.res, fin.origin);
    let sample = |i: usize, j: usize| -> Option<Gouge> {
        let first = g0.ray(i, j).last()?;
        let (x, y) = (o.x + (i as f64 + 0.5) * res, o.y + (j as f64 + 0.5) * res);
        // The view faces the stock above `|y|`, within 45° of its Z axis.
        let floor = y.abs();
        let top = g.ray(i, j).last().map_or(o.z, |s| o.z + f64::from(s.hi));
        // Only cut rays can be gouged: the part is not queried elsewhere.
        if top >= o.z + f64::from(first.hi) || o.z + f64::from(first.hi) < floor - res {
            return None;
        }
        let faces = top >= floor;
        // The stock's surface this view sees; cut through below its floor,
        // the floor.
        let surf = if faces { top } else { floor };
        let pt = part.top(x, y)?;
        if !faces && pt <= floor {
            return None;
        }
        // Along the radius; a height below the axis is on the other side,
        // and counts as the axis.
        let below = radius(y, pt.max(0.0)) - radius(y, surf.max(0.0));
        if below <= limit {
            return None;
        }
        let ring = (0..RING).all(|k| {
            let (sn, cs) = libm::sincos(k as f64 * TAU / RING as f64);
            let yr = y + limit * sn;
            part.top(x + limit * cs, yr)
                .is_some_and(|h| radius(yr, h.max(0.0)) - radius(y, surf.max(0.0)) >= limit)
        });
        ring.then_some(Gouge {
            i,
            j,
            part: pt,
            top: surf,
            depth: below,
        })
    };
    let rows: Option<Vec<Vec<Gouge>>> = (0..nv)
        .into_par_iter()
        .map(|j| (!stop()).then(|| (0..nu).filter_map(|i| sample(i, j)).collect()))
        .collect();
    Some(rows?.into_iter().flatten().collect())
}

/// The first chord that cut each gouged ray of view `k` (stock `d`) below
/// the part, or failing that down to its stock, as findings in the stock
/// frame.
fn attribute(
    sim: &Simulation,
    d: &TriDexel,
    k: usize,
    gouges: &[Gouge],
    limit: f64,
) -> Vec<Finding> {
    if gouges.is_empty() {
        return Vec::new();
    }
    let g = &d.grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, d.res, d.origin);
    // From the view back to the stock frame.
    let back = 4 - k % 4;
    let up = quarter(DVec3::Z, back);
    let mut index = vec![u32::MAX; nu * nv];
    for (n, x) in gouges.iter().enumerate() {
        index[x.j * nu + x.i] = n as u32;
    }
    let mut owner = vec![u32::MAX; gouges.len()];
    let mut fallback = vec![u32::MAX; gouges.len()];
    let mut left = gouges.len();
    let highest = gouges
        .iter()
        .map(|x| x.part)
        .fold(f64::NEG_INFINITY, f64::max);
    for (ci, c) in sim.chords.iter().enumerate() {
        let s = &c.sweep;
        if left == 0 {
            break;
        }
        let (lo, hi) = quarter_box(s.min, s.max, k);
        if lo.z > highest {
            continue;
        }
        let (Some((i0, i1)), Some((j0, j1))) = (
            ray_range(lo.x, hi.x, o.x, res, nu),
            ray_range(lo.y, hi.y, o.y, res, nv),
        ) else {
            continue;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                let n = index[j * nu + i];
                if n == u32::MAX || owner[n as usize] != u32::MAX {
                    continue;
                }
                let x = &gouges[n as usize];
                let ray = DVec3::new(
                    o.x + (i as f64 + 0.5) * res,
                    o.y + (j as f64 + 0.5) * res,
                    o.z,
                );
                let Some((t0, _)) = s.ray(quarter(ray, back), up) else {
                    continue;
                };
                let bottom = o.z + t0;
                if bottom < x.part - limit {
                    owner[n as usize] = ci as u32;
                    left -= 1;
                } else if bottom <= x.top + 1e-3 && fallback[n as usize] == u32::MAX {
                    fallback[n as usize] = ci as u32;
                }
            }
        }
    }
    gouges
        .iter()
        .zip(owner.iter().zip(&fallback))
        .filter_map(|(x, (&a, &b))| {
            let ci = if a != u32::MAX { a } else { b };
            let c = sim.chords.get(ci as usize)?;
            let p = DVec3::new(
                o.x + (x.i as f64 + 0.5) * res,
                o.y + (x.j as f64 + 0.5) * res,
                x.top,
            );
            Some(Finding {
                check: Check::Gouge,
                toolpath: c.toolpath as usize,
                segment: c.segment as usize,
                position: quarter(p, back),
                depth: x.depth,
            })
        })
        .collect()
}

/// Findings by where they are, for the nearest within a distance.
pub(crate) struct Places {
    near: f64,
    at: Vec<DVec3>,
    grid: std::collections::BTreeMap<[i32; 3], Vec<usize>>,
}

impl Places {
    pub fn new(f: &[Finding], near: f64) -> Places {
        let mut p = Places {
            near,
            at: f.iter().map(|f| f.position).collect(),
            grid: Default::default(),
        };
        for (n, &q) in p.at.iter().enumerate() {
            let c = (q / near).floor().as_ivec3().to_array();
            p.grid.entry(c).or_default().push(n);
        }
        p
    }

    /// The finding nearest to `p`, within the distance.
    pub fn nearest(&self, p: DVec3) -> Option<usize> {
        if self.at.is_empty() {
            return None;
        }
        let c = (p / self.near).floor().as_ivec3().to_array();
        let mut best: Option<(f64, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let Some(ns) = self.grid.get(&[c[0] + dx, c[1] + dy, c[2] + dz]) else {
                        continue;
                    };
                    for &n in ns {
                        let d = (self.at[n] - p).length();
                        if d <= self.near && best.is_none_or(|(b, m)| (d, n) < (b, m)) {
                            best = Some((d, n));
                        }
                    }
                }
            }
        }
        best.map(|(_, n)| n)
    }
}

/// The gouges of both checks, each place once: a finding of the quarter
/// views within `near` of one along the radius is the same gouge, kept
/// with the larger depth (and that finding's place and chord). Deepest
/// first.
pub(crate) fn merge(radial: Vec<Finding>, quarters: Vec<Finding>, near: f64) -> Vec<Finding> {
    // Matched by where the radial findings were, whichever is kept.
    let places = Places::new(&radial, near);
    let mut out = radial;
    for q in quarters {
        match places.nearest(q.position) {
            Some(n) => {
                if q.depth > out[n].depth {
                    out[n] = q;
                }
            }
            None => out.push(q),
        }
    }
    out.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    out
}

#[cfg(test)]
mod tests;
