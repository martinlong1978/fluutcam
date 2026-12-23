// SPDX-License-Identifier: MIT OR Apache-2.0

//! Parts made of upright blocks, for which how far a tool is inside the part
//! is a distance to rectangles: a check that shares nothing with the regions
//! and the drops of the crate.

#![allow(dead_code)]

use fluut_cam::Generated;
use fluut_cam::cutter::synth::{Builder, cuboid};
use fluut_cam::geometry::{BodyGeom, SetupBody, SetupGeometry};
use fluut_geom::Point3;
use fluut_path::Motion;

/// Material this little above the tip is none, mm.
pub const CLEAR: f64 = 2e-3;

/// A block from its lowest to its highest corner.
pub type Block = ([f64; 3], [f64; 3]);

/// A part of blocks; body `b-<i>` is block `i`.
#[derive(Clone, Debug)]
pub struct Blocks(pub Vec<Block>);

impl Blocks {
    pub fn geometry(&self) -> SetupGeometry {
        let p = |v: [f64; 3]| Point3::new(v[0], v[1], v[2]);
        let bodies = self
            .0
            .iter()
            .enumerate()
            .map(|(i, &(lo, hi))| {
                let id = format!("b-{i}");
                let mut b = Builder::new(&id);
                cuboid(&mut b, p(lo), p(hi));
                SetupBody {
                    id,
                    geom: BodyGeom::Brep(b.build()),
                }
            })
            .collect();
        SetupGeometry { bodies }
    }

    /// How far a cylinder of radius `r` that stands on `p` and has no top
    /// goes into the part sideways: over 0 when it does.
    pub fn depth(&self, p: Point3, r: f64) -> f64 {
        self.0
            .iter()
            .filter(|(_, hi)| hi[2] > p.z() + CLEAR)
            .map(|(lo, hi)| {
                let d = |x: f64, i: usize| (lo[i] - x).max(x - hi[i]);
                let (dx, dy) = (d(p.x(), 0), d(p.y(), 1));
                // Inside the block: less than nothing away from its sides.
                let away = if dx.max(dy) <= 0.0 {
                    dx.max(dy)
                } else {
                    libm::hypot(dx.max(0.0), dy.max(0.0))
                };
                r - away
            })
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// How far the part stands above the tip of a flat tool of radius `r` at
    /// `p`; 0 when it does not.
    pub fn above(&self, p: Point3, r: f64) -> f64 {
        let one = |b: &Block| Blocks(vec![*b]).depth(p, r) > 0.0;
        self.0
            .iter()
            .filter(|b| one(b))
            .map(|(_, hi)| hi[2] - p.z())
            .fold(0.0, f64::max)
    }

    /// The deepest that a tool of radius `r` goes into the part along the
    /// moves of `res`, and the motion it does so on.
    pub fn deepest(&self, res: &Generated, r: f64) -> (f64, Option<Motion>) {
        let mut worst = (f64::NEG_INFINITY, None);
        along(res, |p, m| {
            let deep = self.depth(p, r);
            if deep > worst.0 {
                worst = (deep, Some(m));
            }
        });
        worst
    }
}

/// Calls `f` with points at most 0.05 mm apart along every move of `res`.
pub fn along(res: &Generated, mut f: impl FnMut(Point3, Motion)) {
    for s in res.result.segments() {
        let Some(m) = s.motion().map(|m| m.motion) else {
            continue;
        };
        for l in fluut_path::linearize(s, 1e-3) {
            let (a, b) = (l.start().unwrap().xyz, l.end().unwrap().xyz);
            let n = (a.distance(b) / 0.05).ceil().max(1.0) as usize;
            for k in 0..=n {
                f(a.lerp(b, k as f64 / n as f64), m);
            }
        }
    }
}
