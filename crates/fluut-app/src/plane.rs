// SPDX-License-Identifier: MIT OR Apache-2.0

//! The artwork of a Sheet in the plane of the sheet, for the 2D view (D19
//! §5.1): what belongs to which artwork, and how far it reaches.
//!
//! All places are in the frame of the scene, in mm: the work zero is its
//! origin, X goes to the right and Y to the back.

use crate::scene::SetupScene;
use fluut_core::artwork::split;
use std::ops::Range;

/// A point in the plane, mm.
pub type P2 = [f64; 2];

/// Least X and Y, greatest X and Y.
pub type Box2 = [f64; 4];

/// One artwork as the scene draws it.
#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub artwork: String,
    /// Its curves, by the pick index of the scene.
    pub edges: Range<u32>,
    /// The smallest convex shape round what is drawn of it, counter-clockwise.
    /// All of it is on the sheet exactly when this is.
    pub hull: Vec<P2>,
}

impl Piece {
    pub fn bounds(&self) -> Box2 {
        box_of(&self.hull)
    }
}

/// The artwork of one scene.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Plane {
    /// In drawing order.
    pub pieces: Vec<Piece>,
    /// The sheet itself.
    pub sheet: Option<Box2>,
}

impl Plane {
    pub fn new(scene: &SetupScene) -> Plane {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut points: Vec<P2> = Vec::new();
        let close = |pieces: &mut Vec<Piece>, points: &mut Vec<P2>| {
            if let Some(p) = pieces.last_mut() {
                p.hull = hull(std::mem::take(points));
            }
        };
        for (i, id) in scene.edge_ids.iter().enumerate() {
            let Some((artwork, _)) = split(id) else {
                continue;
            };
            let i = i as u32;
            if pieces.last().is_none_or(|p| p.artwork != artwork) {
                close(&mut pieces, &mut points);
                pieces.push(Piece {
                    artwork: artwork.to_owned(),
                    edges: i..i,
                    hull: Vec::new(),
                });
            }
            if let Some(p) = pieces.last_mut() {
                p.edges.end = i + 1;
            }
            points.extend(lines_of(scene, i).flatten());
        }
        close(&mut pieces, &mut points);
        Plane {
            pieces,
            sheet: scene
                .stock
                .map(|b| [b.min[0], b.min[1], b.max[0], b.max[1]].map(f64::from)),
        }
    }

    pub fn piece(&self, artwork: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.artwork == artwork)
    }
}

/// The lines that curve `i` of `scene` is drawn with.
pub fn lines_of(scene: &SetupScene, i: u32) -> impl Iterator<Item = [P2; 2]> + '_ {
    let r = (scene.edges.ranges.get(i as usize)).map_or(0..0, |r| r[0] as usize..r[1] as usize);
    let at = |p: &[f32; 3]| [f64::from(p[0]), f64::from(p[1])];
    (scene.edges.points[r].as_chunks::<2>().0.iter()).map(move |s| [at(&s[0]), at(&s[1])])
}

/// The box round `points`; one of nothing holds no point.
pub fn box_of(points: &[P2]) -> Box2 {
    let none = [
        f64::INFINITY,
        f64::INFINITY,
        f64::NEG_INFINITY,
        f64::NEG_INFINITY,
    ];
    points.iter().fold(none, |b, p| {
        [
            b[0].min(p[0]),
            b[1].min(p[1]),
            b[2].max(p[0]),
            b[3].max(p[1]),
        ]
    })
}

/// Twice the area of the triangle; above 0 when it turns to the left.
fn turn(a: P2, b: P2, c: P2) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// The convex hull of `points`, counter-clockwise, without points on its
/// sides.
fn hull(mut points: Vec<P2>) -> Vec<P2> {
    points.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    points.dedup();
    if points.len() < 3 {
        return points;
    }
    let half = |points: &mut dyn Iterator<Item = &P2>| {
        let mut out: Vec<P2> = Vec::new();
        for p in points {
            while out.len() > 1 && turn(out[out.len() - 2], out[out.len() - 1], *p) <= 0.0 {
                out.pop();
            }
            out.push(*p);
        }
        out.pop();
        out
    };
    let mut out = half(&mut points.iter());
    out.extend(half(&mut points.iter().rev()));
    out
}

/// Slanted lines, `step` apart, over the part of the convex shape `shape`
/// that is outside the box `keep`: the sign for artwork past the edge of the
/// sheet. All lines of a view lie on one pattern, which `keep` holds.
pub fn hatch(shape: &[P2], keep: Box2, step: f64) -> Vec<[P2; 2]> {
    // A line is x + y = c, and a place on it is its x.
    let c_of = |p: &P2| p[0] + p[1];
    let origin = keep[0] + keep[1];
    let (lo, hi) = (shape.iter().map(c_of))
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), c| {
            (a.min(c), b.max(c))
        });
    if shape.len() < 3 || step <= 0.0 || !(hi - lo).is_finite() || (hi - lo) / step > 1e4 {
        return Vec::new();
    }
    let mut out = Vec::new();
    let first = ((lo - origin) / step).ceil() as i64;
    let last = ((hi - origin) / step).floor() as i64;
    for k in first..=last {
        let c = origin + k as f64 * step;
        let cuts = (0..shape.len()).filter_map(|i| {
            let (a, b) = (shape[i], shape[(i + 1) % shape.len()]);
            let (da, db) = (c_of(&a) - c, c_of(&b) - c);
            ((da <= 0.0) != (db <= 0.0)).then(|| a[0] + (b[0] - a[0]) * da / (da - db))
        });
        let (from, to) = cuts.fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), x| {
            (a.min(x), b.max(x))
        });
        if from >= to {
            continue;
        }
        // Where the line is in the box.
        let (a, b) = (keep[0].max(c - keep[3]), keep[2].min(c - keep[1]));
        let parts = if a < b {
            [(from, to.min(a)), (from.max(b), to)]
        } else {
            [(from, to), (0.0, 0.0)]
        };
        for (x0, x1) in parts {
            if x1 - x0 > 1e-9 {
                out.push([[x0, c - x0], [x1, c - x1]]);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
