// SPDX-License-Identifier: MIT OR Apache-2.0

//! The stock a Setup carries on from earlier Setups at another angle about X
//! (D11 §2, #107).
//!
//! At a quarter turn the rays of the parent's stock map onto the child's
//! ([`TriDexel::turned_quarter`]). At any other angle they do not, and
//! sampling one set of rays from the other would lose or invent material. So
//! the child's rays are filled with the first Setup's raw stock, turned, and
//! every chord of the earlier Setups cuts them again, turned the same way. The
//! chords are exact volumes, so nothing is resampled and the error does not
//! grow along a chain of Setups.
//!
//! **Never less than the material.** The tools that cut again are smaller by
//! [`SHRINK`] on every side, which is more than the line test on a tilted
//! tool can be out ([`GJK_EPS`]). A vertical tool of an earlier Setup is also
//! no longer than the material it met there needs ([`Tops`]): a long shank at
//! an angle reaches most of the rays, and most of them in air. That can only
//! leave more: at worst the upper part of a free-standing wall thinner than
//! the ray spacing, which the earlier simulation did not see.

use crate::dexel::TriDexel;
use crate::run::{Cancelled, Monitor, Simulation};
use crate::sim::{BATCH, cut_chords, ray_range};
use crate::stock::Stock;
use crate::sweep::{GJK_EPS, Sweep};
use crate::tool::{Pose, Tool};
use fluut_geom::{Aabb3, Point3};
use glam::DVec3;
use rayon::prelude::*;

/// How much smaller the tools are that cut a carried stock again, mm: the
/// most material it has beyond the earlier Setup's stock, measured square to
/// a cut face.
pub const SHRINK: f64 = 2.0 * GJK_EPS;

/// A turn about X, `(y, z)` to `(y cos − z sin, y sin + z cos)`: exact at
/// quarter turns.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Turn {
    sin: f64,
    cos: f64,
}

impl Turn {
    pub fn degrees(deg: f64) -> Turn {
        let q = deg.rem_euclid(360.0);
        let (sin, cos) = if q == 0.0 {
            (0.0, 1.0)
        } else if q == 90.0 {
            (1.0, 0.0)
        } else if q == 180.0 {
            (0.0, -1.0)
        } else if q == 270.0 {
            (-1.0, 0.0)
        } else {
            libm::sincos(q.to_radians())
        };
        Turn { sin, cos }
    }

    pub fn apply(&self, p: DVec3) -> DVec3 {
        DVec3::new(
            p.x,
            p.y * self.cos - p.z * self.sin,
            p.y * self.sin + p.z * self.cos,
        )
    }

    fn inverse(&self) -> Turn {
        Turn {
            sin: -self.sin,
            cos: self.cos,
        }
    }
}

/// An earlier Setup's simulation and the turn from its frame to the
/// child's.
#[derive(Copy, Clone, Debug)]
pub struct Earlier<'a> {
    pub sim: &'a Simulation,
    pub turn: Turn,
}

/// Rays at spacing `res` over the raw `stock` turned by `turn`.
fn turned_stock(stock: &Stock, turn: Turn, res: f64) -> TriDexel {
    // A cylinder on X is the same in every turn.
    let Stock::Box { min, max } = *stock else {
        return TriDexel::new(stock, res);
    };
    let (lo, hi) = (min.0, max.0);
    let mut b = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    for y in [lo.y, hi.y] {
        for z in [lo.z, hi.z] {
            for x in [lo.x, hi.x] {
                let p = turn.apply(DVec3::new(x, y, z));
                b = (b.0.min(p), b.1.max(p));
            }
        }
    }
    let back = turn.inverse();
    let bbox = Aabb3 {
        min: Point3(b.0),
        max: Point3(b.1),
    };
    TriDexel::filled(&bbox, res, |p, k| {
        let mut e = DVec3::ZERO;
        e[k] = 1.0;
        let (o, e) = (back.apply(p), back.apply(e));
        let (mut t0, mut t1) = (0.0f64, b.1[k] - b.0[k]);
        for a in 0..3 {
            if e[a] == 0.0 {
                if o[a] < lo[a] || o[a] > hi[a] {
                    return None;
                }
            } else {
                let (s, t) = ((lo[a] - o[a]) / e[a], (hi[a] - o[a]) / e[a]);
                t0 = t0.max(s.min(t));
                t1 = t1.min(s.max(t));
            }
        }
        (t0 < t1).then_some((t0, t1))
    })
}

/// `s` turned by `turn`, with its tool smaller by [`SHRINK`] on every side.
/// `None` when nothing of the tool is left.
fn again(s: &Sweep, turn: Turn) -> Option<Sweep> {
    let t = s.tool;
    let radius = t.radius - SHRINK;
    if radius <= 0.0 {
        return None;
    }
    // How far the tip rises for the bottom to move in by `SHRINK`.
    let (tool, rise) = match t.cone {
        // A cone's face moves in by the rise times the sine of its half
        // angle.
        Some((tip, tan)) => (
            Tool {
                radius,
                corner: 0.0,
                cone: Some((tip.min(radius), tan)),
            },
            SHRINK * (1.0 + 1.0 / (tan * tan)).sqrt(),
        ),
        // The corner keeps its centre, so its radius shrinks with the
        // tool's. A sharp corner stays sharp.
        None => (
            Tool {
                radius,
                corner: (t.corner - SHRINK).max(0.0),
                cone: None,
            },
            SHRINK,
        ),
    };
    let pose = |p: &Pose| {
        let axis = turn.apply(p.axis);
        Pose {
            tip: turn.apply(p.tip) + axis * rise,
            axis,
            length: p.length,
        }
    };
    Some(Sweep::new(tool, pose(&s.p0), pose(&s.p1)))
}

/// The highest material of a stock over its Z rays.
struct Tops<'a>(&'a TriDexel);

impl Tops<'_> {
    /// `s` with its tool cut down to the material near it; `None` when
    /// there is none. Tilted tools stay as they are.
    fn trimmed(&self, s: &Sweep) -> Option<Sweep> {
        if !s.fixed_axis || s.p0.axis != DVec3::Z {
            return Some(*s);
        }
        let d = self.0;
        let g = &d.grids[2];
        // A wall whose skin lies between two rays is found by the ray
        // behind it.
        let near = 1.5 * d.res;
        let range =
            |k: usize, n: usize| ray_range(s.min[k] - near, s.max[k] + near, d.origin[k], d.res, n);
        let ((i0, i1), (j0, j1)) = (range(0, g.nu)?, range(1, g.nv)?);
        let top = (j0..=j1)
            .flat_map(|j| (i0..=i1).filter_map(move |i| g.ray(i, j).last()))
            .fold(f32::NEG_INFINITY, |m, s| m.max(s.hi));
        let low = s.p0.tip.z.min(s.p1.tip.z);
        let need = d.origin.z + f64::from(top) + d.res - low;
        if need <= 0.0 {
            return None;
        }
        let cut = |p: &Pose| Pose {
            length: p.length.min(need),
            ..*p
        };
        Some(Sweep::new(s.tool, cut(&s.p0), cut(&s.p1)))
    }
}

/// The stock at rays `res` apart that a Setup starts from when it carries on
/// from the `earlier` Setups, first to last: the raw stock of the first, cut
/// by all of them. `turn`s lead to the new Setup's frame.
pub fn carried(
    earlier: &[Earlier],
    res: f64,
    monitor: &dyn Monitor,
) -> Result<Option<TriDexel>, Cancelled> {
    let Some(first) = earlier.first() else {
        return Ok(None);
    };
    let mut d = turned_stock(&first.sim.stock, first.turn, res);
    let total = earlier.iter().map(|e| e.sim.chords.len() as u64).sum();
    let mut done = 0;
    for e in earlier {
        let n = e.sim.chords.len();
        let mut from = 0;
        while from < n {
            monitor.progress(done + from as u64, total);
            // The stock before a run of chords bounds what they met.
            let (_, before) = e.sim.checkpoint_at(from);
            let to = (from + BATCH).min(e.sim.next_checkpoint(from));
            let tops = Tops(before);
            let sweeps: Vec<Sweep> = e.sim.chords[from..to]
                .par_iter()
                .filter_map(|c| again(&tops.trimmed(&c.sweep)?, e.turn))
                .collect();
            cut_chords(&mut d, &sweeps, None, &|_| monitor.cancelled());
            if monitor.cancelled() {
                return Err(Cancelled);
            }
            from = to;
        }
        done += n as u64;
    }
    monitor.progress(total, total);
    Ok(Some(d))
}

#[cfg(test)]
mod tests;
