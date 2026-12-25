// SPDX-License-Identifier: MIT OR Apache-2.0

//! Gouge and rest-material checks against the part, and the index turn
//! check (D11 §5).
//!
//! The part is given by its exact top height on vertical lines ([`Part`]),
//! which is all a three-axis tool can reach. Each Z ray of the final stock
//! is a sample: its material top is compared with the part's top there.
//!
//! - **Gouge:** the stock top is below the part's top by more than the
//!   threshold, and so is it at every point of a ring of that radius around
//!   the ray. The ring keeps a ray next to a vertical wall, whose top is the
//!   wall's but whose distance to the wall is tiny, from counting.
//! - **Rest:** material above the part by more than the tolerance, summed
//!   over the part's footprint, and the stock left where there is no part.
//!
//! A gouge is attributed to the first chord that cut its ray below the
//! part. The dexel spacing only sets where samples are taken; distances come
//! from the exact part.
//!
//! A rotary Setup is checked along the true radius at every angle instead
//! ([`around`], #77).
//!
//! [`index_turn`] checks the stock against the tool while A turns between
//! Setups.

use crate::dexel::TriDexel;
use crate::mesh::{GOUGE, OFF, REST, WITHIN};
use crate::run::{Assembly, Check, Finding, Simulation};
use crate::sim::ray_range;
use glam::DVec3;
use rayon::prelude::*;
use std::collections::HashMap;
use std::sync::Arc;

pub mod around;
pub use around::{RadialHeights, TurnedPart, angle_count};

/// The part to verify against, in the stock frame.
pub trait Part: Sync {
    /// The top of the part on the vertical line through `(x, y)`, or `None`
    /// where the line misses it.
    fn top(&self, x: f64, y: f64) -> Option<f64>;

    /// An owned distance query on the part's exact surface, kept to colour
    /// the stock by its true distance to the part (D11 §5, §10). `None`
    /// colours by the vertical distance at the Z rays.
    fn clearance(&self) -> Option<Arc<dyn Clearance>> {
        None
    }
}

/// How near the part is to a point.
pub trait Clearance: Send + Sync + std::fmt::Debug {
    /// The lowest height `z` such that a ball of radius `r` centred at
    /// `(x, y, z)` touches nothing of the part, nor lies inside it: the
    /// part's surface offset by `r`, seen from above. A point `(x, y, z)` is
    /// at least `r` from the part (outside it) when `z` is at or above this.
    /// `None` where the part is not under the ball at all. Must depend on
    /// its arguments only.
    fn clear_height(&self, x: f64, y: f64, r: f64) -> Option<f64>;
}

/// Material left against the part.
#[derive(Copy, Clone, PartialEq, Debug, Default)]
pub struct Rest {
    /// Volume above the part by more than the tolerance, over its
    /// footprint, mm³.
    pub on_part: f64,
    /// Stock left where there is no part below, mm³.
    pub off_part: f64,
    /// Thickest rest on the part, mm, and the stock top there.
    pub max: f64,
    pub at: DVec3,
}

/// The part's top at every Z ray of the stock, kept from the verification
/// to paint the stock (D11 §5).
#[derive(Clone, Debug)]
pub struct PartHeights {
    /// Gouge tolerance, mm.
    pub tol: f64,
    /// By Z ray, row by row; NaN where the ray misses the part or the
    /// stock.
    pub top: Vec<f32>,
    /// The part's distance query, when it has one.
    pub clearance: Option<Arc<dyn Clearance>>,
    /// Answers of `clearance` by position, kept from one mesh update to the
    /// next. Never changes a result.
    pub cache: Arc<ClearCache>,
}

const SHARDS: usize = 64;
/// Answers kept per shard before it is emptied.
const SHARD_LIMIT: usize = 1 << 15;

/// Remembers `Clearance::clear_height` answers by position (the bits of the
/// two `f32` coordinates), at the tolerance of its `PartHeights`. The answer
/// is a function of the position alone, so the cache only saves time: what
/// it holds, and when a shard is emptied, never reaches a result. The
/// vertices up a vertical wall share one answer.
pub struct ClearCache {
    shards: Vec<std::sync::Mutex<HashMap<[u32; 2], Option<f64>>>>,
}

impl std::fmt::Debug for ClearCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClearCache")
    }
}

impl Default for ClearCache {
    fn default() -> ClearCache {
        ClearCache::new()
    }
}

impl ClearCache {
    pub fn new() -> ClearCache {
        ClearCache {
            shards: (0..SHARDS).map(|_| Default::default()).collect(),
        }
    }

    /// The remembered answer at `key`, else `answer()`.
    pub fn get_or(&self, key: [u32; 2], answer: impl FnOnce() -> Option<f64>) -> Option<f64> {
        let mix = key.iter().fold(0u32, |h, &k| {
            (h ^ k).wrapping_mul(0x9E37_79B1).rotate_left(13)
        });
        let Some(shard) = self.shards.get(mix as usize % SHARDS) else {
            return answer();
        };
        if let Some(a) = shard.lock().ok().and_then(|m| m.get(&key).copied()) {
            return a;
        }
        let a = answer();
        if let Ok(mut m) = shard.lock() {
            if m.len() >= SHARD_LIMIT {
                m.clear();
            }
            m.insert(key, a);
        }
        a
    }
}

impl PartHeights {
    /// The rest class of Z ray `idx` whose material top is `top`: above the
    /// part by more than the tolerance, below it by more than the gouge
    /// threshold, or within. For display: there is no ring test.
    pub fn class(&self, idx: usize, top: f64) -> u8 {
        let p = self.top[idx];
        if p.is_nan() {
            return OFF;
        }
        let p = f64::from(p);
        if top - p > self.tol {
            REST
        } else if top < p - self.tol * (1.0 + SAGITTA) {
            GOUGE
        } else {
            WITHIN
        }
    }
}

/// Points on the ring around a gouge candidate.
const RING: usize = 8;

/// Threshold over the tolerance: the chords of an arc lie inside it by up
/// to a quarter of the tolerance (see `Simulation::run`).
const SAGITTA: f64 = 0.25;

/// A gouged Z ray.
#[derive(Copy, Clone, Debug)]
struct Gouge {
    i: usize,
    j: usize,
    part: f64,
    top: f64,
    depth: f64,
}

/// One Z ray's result: a gouge, or rest on or off the part.
#[derive(Copy, Clone, Debug, Default)]
struct Sample {
    gouge: Option<Gouge>,
    on: f64,
    off: f64,
    rest: f64,
    top: f64,
    part: Option<f64>,
}

/// `p` turned `k` quarter turns about X, each `(x, y, z)` to `(x, −z, y)`,
/// as [`TriDexel::turned_quarter`] turns the stock: the stock's `+Z`, `+Y`,
/// `−Z` and `−Y` face up for `k` = 0 to 3.
pub fn quarter(p: DVec3, k: usize) -> DVec3 {
    (0..k % 4).fold(p, |p, _| DVec3::new(p.x, -p.z, p.y))
}

/// What the check of a three-axis stock found: the gouges as findings, the
/// rest, and the part's top at each Z ray (NaN where it misses).
type TopResult = (Vec<Finding>, Rest, Vec<f32>);

fn check_top(
    sim: &Simulation,
    part: &dyn Part,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<TopResult> {
    let d = sim.stock_final();
    let g = &d.grids[2];
    let g0 = &sim.stock_initial().grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, d.res, d.origin);
    let limit = tol * (1.0 + SAGITTA);
    let area = res * res;
    let sample = |i: usize, j: usize| -> Sample {
        let Some(first) = g0.ray(i, j).last() else {
            return Sample::default();
        };
        let (x, y) = (o.x + (i as f64 + 0.5) * res, o.y + (j as f64 + 0.5) * res);
        let spans = g.ray(i, j);
        let top = spans.last().map_or(o.z, |s| o.z + f64::from(s.hi));
        let cut = top < o.z + f64::from(first.hi);
        let Some(pt) = part.top(x, y) else {
            let len: f64 = spans.iter().map(|s| f64::from(s.hi - s.lo)).sum();
            return Sample {
                off: len * area,
                ..Sample::default()
            };
        };
        let mut s = Sample {
            top,
            part: Some(pt),
            ..Sample::default()
        };
        let above = top - pt;
        if above > tol {
            s.on = above * area;
            s.rest = above;
        }
        if cut && top < pt - limit {
            let ring = (0..RING).all(|k| {
                let (sn, cs) = libm::sincos(k as f64 * std::f64::consts::TAU / RING as f64);
                part.top(x + limit * cs, y + limit * sn)
                    .is_some_and(|h| h >= top + limit)
            });
            if ring {
                s.gouge = Some(Gouge {
                    i,
                    j,
                    part: pt,
                    top,
                    depth: -above,
                });
            }
        }
        s
    };
    let rows: Option<Vec<Vec<Sample>>> = (0..nv)
        .into_par_iter()
        .map(|j| (!stop()).then(|| (0..nu).map(|i| sample(i, j)).collect()))
        .collect();
    let rows = rows?;
    let mut rest = Rest::default();
    let mut gouges = Vec::new();
    // In row order, so the sums do not depend on the thread count.
    for s in rows.iter().flatten() {
        rest.on_part += s.on;
        rest.off_part += s.off;
        if s.rest > rest.max {
            rest.max = s.rest;
            rest.at = DVec3::new(0.0, 0.0, s.top);
        }
        gouges.extend(s.gouge);
    }
    if rest.max > 0.0
        && let Some((i, j)) = rows
            .iter()
            .enumerate()
            .find_map(|(j, r)| r.iter().position(|s| s.rest == rest.max).map(|i| (i, j)))
    {
        rest.at.x = o.x + (i as f64 + 0.5) * res;
        rest.at.y = o.y + (j as f64 + 0.5) * res;
    }
    let top = rows
        .iter()
        .flatten()
        .map(|s| s.part.map_or(f32::NAN, |p| p as f32))
        .collect();
    Some((attribute(sim, &gouges, limit), rest, top))
}

pub(crate) fn gouges_and_rest(
    sim: &Simulation,
    part: &dyn Part,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Finding>, Rest, PartHeights)> {
    let (findings, rest, top) = check_top(sim, part, tol, stop)?;
    let heights = PartHeights {
        tol,
        top,
        clearance: part.clearance(),
        cache: Arc::new(ClearCache::new()),
    };
    Some((findings, rest, heights))
}

/// The chord to name for a gouge: `owner`, or the last one if none was found.
/// The name can be wrong then, but a measured gouge is never left out (#211).
fn maker<C>(chords: &[C], owner: u32) -> Option<&C> {
    chords.get(owner as usize).or(chords.last())
}

/// The first chord that cut each gouged Z ray below the part (or, failing
/// that, down to its final top), as findings.
fn attribute(sim: &Simulation, gouges: &[Gouge], limit: f64) -> Vec<Finding> {
    if gouges.is_empty() {
        return Vec::new();
    }
    let d = sim.stock_final();
    let g = &d.grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, d.res, d.origin);
    let mut index = vec![u32::MAX; nu * nv];
    for (k, x) in gouges.iter().enumerate() {
        index[x.j * nu + x.i] = k as u32;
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
        if s.min.z > highest {
            continue;
        }
        let (Some((i0, i1)), Some((j0, j1))) = (
            ray_range(s.min.x, s.max.x, o.x, res, nu),
            ray_range(s.min.y, s.max.y, o.y, res, nv),
        ) else {
            continue;
        };
        for j in j0..=j1 {
            for i in i0..=i1 {
                let k = index[j * nu + i];
                if k == u32::MAX || owner[k as usize] != u32::MAX {
                    continue;
                }
                let x = &gouges[k as usize];
                let ray = DVec3::new(
                    o.x + (i as f64 + 0.5) * res,
                    o.y + (j as f64 + 0.5) * res,
                    o.z,
                );
                let Some((t0, _)) = s.ray(ray, DVec3::Z) else {
                    continue;
                };
                let bottom = o.z + t0;
                if bottom < x.part - limit {
                    owner[k as usize] = ci as u32;
                    left -= 1;
                } else if bottom <= x.top + 1e-3 && fallback[k as usize] == u32::MAX {
                    fallback[k as usize] = ci as u32;
                }
            }
        }
    }
    let mut out: Vec<Finding> = gouges
        .iter()
        .zip(owner.iter().zip(&fallback))
        .filter_map(|(x, (&a, &b))| {
            let ci = if a != u32::MAX { a } else { b };
            let c = maker(&sim.chords, ci)?;
            Some(Finding {
                check: Check::Gouge,
                toolpath: c.toolpath as usize,
                segment: c.segment as usize,
                position: DVec3::new(
                    o.x + (x.i as f64 + 0.5) * res,
                    o.y + (x.j as f64 + 0.5) * res,
                    x.top,
                ),
                depth: x.depth,
            })
        })
        .collect();
    // Deepest first, so that it is the one kept per segment.
    out.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    out
}

#[cfg(test)]
mod tests;

/// How far material turning about the X axis reaches into a tool assembly
/// that points up from `tip`, or `None` when the turn is clear (D11 §5
/// "index turn"). Conservative: the material is turned a full revolution,
/// each Z ray's radius is grown by the ray spacing for the material between
/// rays, and the assembly is a vertical cylinder of its largest radius
/// from the tip up.
pub fn index_turn(stock: &TriDexel, tool: &Assembly, tip: DVec3) -> Option<f64> {
    let r = [tool.shank, tool.holder.map(|h| h.0)]
        .into_iter()
        .flatten()
        .fold(tool.tool.radius, f64::max);
    // The assembly's nearest distance from the axis.
    let dy = (tip.y.abs() - r).max(0.0);
    let dz = tip.z.max(0.0);
    let reach = (dy * dy + dz * dz).sqrt();
    let g = &stock.grids[2];
    let res = stock.res;
    let mut worst = f64::NEG_INFINITY;
    for i in 0..g.nu {
        for j in 0..g.nv {
            let o = g.ray_origin(stock, i, j);
            if (o.x - tip.x).abs() > r + 0.5 * res {
                continue;
            }
            for s in g.ray(i, j) {
                let z = (o.z + f64::from(s.lo))
                    .abs()
                    .max((o.z + f64::from(s.hi)).abs());
                worst = worst.max((o.y * o.y + z * z).sqrt() + res);
            }
        }
    }
    (worst > reach).then_some(worst - reach)
}

/// The material of `stock` whose X lies within `x`, as columns along Z: the
/// X and the Y of each ray and the Z range of the material on it. A ray
/// stands for the material half the spacing of the rays to every side.
pub fn columns(
    stock: &TriDexel,
    x: (f64, f64),
) -> impl Iterator<Item = (f64, f64, (f64, f64))> + '_ {
    let g = &stock.grids[2];
    let half = 0.5 * stock.res;
    (0..g.nu)
        .flat_map(move |i| (0..g.nv).map(move |j| (i, j)))
        .flat_map(move |(i, j)| {
            let o = g.ray_origin(stock, i, j);
            let within = o.x + half > x.0 && o.x - half < x.1;
            let spans = within.then(|| g.ray(i, j).iter()).into_iter().flatten();
            spans.map(move |s| (o.x, o.y, (o.z + f64::from(s.lo), o.z + f64::from(s.hi))))
        })
}
