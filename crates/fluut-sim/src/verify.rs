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
//! A rotary Setup is checked in four quarter views (#45): the stock and the
//! part turned about X by 0, 90, 180 and 270°, each seen from above and
//! checked only where its surface faces that view, with gaps measured
//! along the radius ([`RadialHeights`]).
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

/// A gouged Z ray, in its view's frame.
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
/// as [`TriDexel::turned_quarter`] turns the stock. View `k` of a rotary
/// Setup looks down on the side of the stock that faces `+Z` once turned
/// so: `+Z`, `+Y`, `−Z`, `−Y` of the stock frame for `k` = 0 to 3.
pub fn quarter(p: DVec3, k: usize) -> DVec3 {
    (0..k % 4).fold(p, |p, _| DVec3::new(p.x, -p.z, p.y))
}

/// The box `[lo, hi]` turned `k` quarter turns.
fn quarter_box(lo: DVec3, hi: DVec3, k: usize) -> (DVec3, DVec3) {
    (0..k % 4).fold((lo, hi), |(lo, hi), _| {
        (DVec3::new(lo.x, -hi.z, lo.y), DVec3::new(hi.x, -lo.z, hi.y))
    })
}

/// The distance from the X axis of the point at `(y, z)`.
fn radius(y: f64, z: f64) -> f64 {
    (y * y + z * z).sqrt()
}

/// One view of the stock for the checks: the final and initial stock
/// turned `k` quarter turns, with the part seen the same way. `around`: a
/// view of a rotary Setup, which checks only the stock it faces and
/// measures along the radius (see [`gouges_and_rest_around`]).
struct View<'a> {
    fin: &'a TriDexel,
    init: &'a TriDexel,
    k: usize,
    around: bool,
}

/// What one view found: the gouges as findings in the stock frame, the
/// rest, and the part's top at each Z ray (NaN where it misses).
type ViewResult = (Vec<Finding>, Rest, Vec<f32>);

fn check_view(
    v: &View,
    sim: &Simulation,
    part: &dyn Part,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<ViewResult> {
    let d = v.fin;
    let g = &d.grids[2];
    let g0 = &v.init.grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, d.res, d.origin);
    let around = v.around;
    let limit = tol * (1.0 + SAGITTA);
    let area = res * res;
    // How far height `a` at `ya` is above height `b` at `yb`: along Z, or
    // in a rotary view along the radius. A height below the axis is taken
    // at the axis: the part's top there is on the other side, so the part
    // does not reach up into this view.
    let gap = |ya: f64, a: f64, yb: f64, b: f64| {
        if around {
            radius(ya, a.max(0.0)) - radius(yb, b.max(0.0))
        } else {
            a - b
        }
    };
    // A rotary view: whether the part is on the axis line at each column,
    // so that a ray beside the part is rest around it, not stock off it.
    let beside: Vec<bool> = if around {
        (0..nu)
            .into_par_iter()
            .map(|i| part.top(o.x + (i as f64 + 0.5) * res, 0.0).is_some())
            .collect()
    } else {
        Vec::new()
    };
    let sample = |i: usize, j: usize| -> Sample {
        let Some(first) = g0.ray(i, j).last() else {
            return Sample::default();
        };
        let (x, y) = (o.x + (i as f64 + 0.5) * res, o.y + (j as f64 + 0.5) * res);
        // A rotary view faces the stock above `|y|`, within 45° of its Z
        // axis: the four views share the stock out between them. The part
        // is still sampled a ray spacing beyond, for the paint of the
        // surface at the edge of the view.
        let floor = if around { y.abs() } else { f64::NEG_INFINITY };
        if o.z + f64::from(first.hi) < floor - res {
            return Sample::default();
        }
        let spans = g.ray(i, j);
        let top = spans.last().map_or(o.z, |s| o.z + f64::from(s.hi));
        let cut = top < o.z + f64::from(first.hi);
        let faces = top >= floor;
        // The stock's surface this view sees; cut through below its floor,
        // the floor.
        let surf = if faces { top } else { floor };
        let Some(pt) = part.top(x, y) else {
            let len: f64 = if around {
                spans
                    .iter()
                    .map(|s| (f64::from(s.hi) - f64::from(s.lo).max(floor - o.z)).max(0.0))
                    .sum()
            } else {
                spans.iter().map(|s| f64::from(s.hi - s.lo)).sum()
            };
            // Beside a rotary part: rest around it, the part's top taken
            // on the axis for the paint.
            if around && beside[i] {
                return Sample {
                    on: len * area,
                    part: Some(0.0),
                    ..Sample::default()
                };
            }
            return Sample {
                off: len * area,
                ..Sample::default()
            };
        };
        // Neither the stock nor the part faces this view here.
        if !faces && pt <= floor {
            return Sample {
                part: Some(pt),
                ..Sample::default()
            };
        }
        let mut s = Sample {
            top: surf,
            part: Some(pt),
            ..Sample::default()
        };
        let above = gap(y, surf, y, pt);
        if above > tol {
            s.on = (surf - pt.max(floor)) * area;
            s.rest = above;
        }
        let below = if around {
            above < -limit
        } else {
            top < pt - limit
        };
        if cut && below {
            let ring = (0..RING).all(|k| {
                let (sn, cs) = libm::sincos(k as f64 * std::f64::consts::TAU / RING as f64);
                let yr = y + limit * sn;
                part.top(x + limit * cs, yr).is_some_and(|h| {
                    if around {
                        gap(yr, h, y, surf) >= limit
                    } else {
                        h >= top + limit
                    }
                })
            });
            if ring {
                s.gouge = Some(Gouge {
                    i,
                    j,
                    part: pt,
                    top: surf,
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
        rest.at = quarter(rest.at, 4 - v.k % 4);
    }
    let top = rows
        .iter()
        .flatten()
        .map(|s| s.part.map_or(f32::NAN, |p| p as f32))
        .collect();
    Some((attribute(v, sim, &gouges, limit), rest, top))
}

pub(crate) fn gouges_and_rest(
    sim: &Simulation,
    part: &dyn Part,
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Finding>, Rest, PartHeights)> {
    let v = View {
        fin: sim.stock_final(),
        init: sim.stock_initial(),
        k: 0,
        around: false,
    };
    let (findings, rest, top) = check_view(&v, sim, part, tol, stop)?;
    let heights = PartHeights {
        tol,
        top,
        clearance: part.clearance(),
        cache: Arc::new(ClearCache::new()),
    };
    Some((findings, rest, heights))
}

/// The part's top at the Z rays of one view of a rotary Setup's stock.
#[derive(Clone, Debug)]
pub struct ViewTop {
    /// The view's stock origin (its grid of Z rays starts there).
    pub origin: DVec3,
    pub nu: usize,
    pub nv: usize,
    /// By Z ray, row by row; NaN where the ray misses the part.
    pub top: Vec<f32>,
}

/// The part's tops in the four quarter views of a rotary Setup, kept from
/// the verification to paint the stock by its distance from the part
/// along the radius (D11 §5).
#[derive(Clone, Debug)]
pub struct RadialHeights {
    /// Gouge tolerance, mm.
    pub tol: f64,
    /// Ray spacing, mm.
    pub res: f64,
    /// View `k` is the stock turned `k` quarter turns ([`quarter`]).
    pub views: Vec<ViewTop>,
}

impl RadialHeights {
    /// The rest class of the stock surface at `p` (stock frame): in the view
    /// that faces it, `p`'s radius against the part's radius at the top of
    /// the nearest Z ray. Depends on `p` only.
    pub fn class(&self, p: DVec3) -> u8 {
        for (k, v) in self.views.iter().enumerate() {
            let q = quarter(p, k);
            if q.z < q.y.abs() {
                continue;
            }
            let i = ((q.x - v.origin.x) / self.res).floor();
            let j = ((q.y - v.origin.y) / self.res).floor();
            if i < 0.0 || j < 0.0 || i >= v.nu as f64 || j >= v.nv as f64 {
                return OFF;
            }
            let h = v.top[j as usize * v.nu + i as usize];
            if h.is_nan() {
                return OFF;
            }
            // The part's radius on the ray, against the vertex's; a top
            // below the axis is on the other side, so the part does not
            // reach up into this view there.
            let y = v.origin.y + (j + 0.5) * self.res;
            let gap = radius(q.y, q.z) - radius(y, f64::from(h).max(0.0));
            return if gap > self.tol {
                REST
            } else if gap < -self.tol * (1.0 + SAGITTA) {
                GOUGE
            } else {
                WITHIN
            };
        }
        OFF
    }
}

/// The checks of a rotary Setup (D11 §5) against `parts[k]`, the part
/// turned `k` quarter turns ([`quarter`]) and seen from above. Each view
/// turns the stock the same way and checks only the stock surface within
/// 45° of its Z axis, so every place is checked once. Gaps are measured
/// along the radius between the stock and the part on the same Z ray;
/// the rest volume is that of the columns between them.
pub(crate) fn gouges_and_rest_around(
    sim: &Simulation,
    parts: [&dyn Part; 4],
    tol: f64,
    stop: &(dyn Fn() -> bool + Sync),
) -> Option<(Vec<Finding>, Rest, RadialHeights)> {
    let mut fin = sim.stock_final().clone();
    let mut init = sim.stock_initial().clone();
    let mut findings = Vec::new();
    let mut rest = Rest::default();
    let mut views = Vec::with_capacity(4);
    for (k, part) in parts.into_iter().enumerate() {
        if k > 0 {
            fin = fin.turned_quarter();
            init = init.turned_quarter();
        }
        let v = View {
            fin: &fin,
            init: &init,
            k,
            around: true,
        };
        let (f, r, top) = check_view(&v, sim, part, tol, stop)?;
        findings.extend(f);
        rest.on_part += r.on_part;
        rest.off_part += r.off_part;
        if r.max > rest.max {
            rest.max = r.max;
            rest.at = r.at;
        }
        let g = &fin.grids[2];
        views.push(ViewTop {
            origin: fin.origin,
            nu: g.nu,
            nv: g.nv,
            top,
        });
    }
    findings.sort_by(|a, b| b.depth.total_cmp(&a.depth));
    let heights = RadialHeights {
        tol,
        res: fin.res,
        views,
    };
    Some((findings, rest, heights))
}

/// The rows of Z rays [`gouges_and_rest_around`] checks: those of the four
/// views of `d`.
pub(crate) fn around_rows(d: &TriDexel) -> u64 {
    2 * (d.grids[2].nv + d.grids[0].nv) as u64
}

/// The first chord that cut each gouged ray below the part (or, failing
/// that, down to its final top), as findings in the stock frame.
fn attribute(v: &View, sim: &Simulation, gouges: &[Gouge], limit: f64) -> Vec<Finding> {
    if gouges.is_empty() {
        return Vec::new();
    }
    let d = v.fin;
    let g = &d.grids[2];
    let (nu, nv, res, o) = (g.nu, g.nv, d.res, d.origin);
    // From the view back to the stock frame.
    let back = 4 - v.k % 4;
    let up = quarter(DVec3::Z, back);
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
        let (lo, hi) = quarter_box(s.min, s.max, v.k);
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
                let Some((t0, _)) = s.ray(quarter(ray, back), up) else {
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
