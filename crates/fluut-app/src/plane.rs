// SPDX-License-Identifier: MIT OR Apache-2.0

//! The artwork of a Sheet in the plane of the sheet, for the 2D view (D19
//! §5.1): what belongs to which artwork, and how far it reaches.
//!
//! All places are in the frame of the scene, in mm: the work zero is its
//! origin, X goes to the right and Y to the back.

mod cells;

use crate::scene::{EdgeGeom, SetupScene};
pub use cells::{Cells, Seg};
use fluut_core::artwork::split;
use fluut_geom::{Affine, Point3};
use std::ops::Range;

/// A point in the plane, mm.
pub type P2 = [f64; 2];

/// Least X and Y, greatest X and Y.
pub type Box2 = [f64; 4];

/// A map of the plane: what the dragging of artwork does to it before the
/// project has it. The point `p` goes to `x * p[0] + y * p[1] + o`.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Map2 {
    pub x: P2,
    pub y: P2,
    pub o: P2,
}

impl Default for Map2 {
    /// Everything stays where it is.
    fn default() -> Map2 {
        Map2 {
            x: [1.0, 0.0],
            y: [0.0, 1.0],
            o: [0.0; 2],
        }
    }
}

impl From<&Affine> for Map2 {
    fn from(a: &Affine) -> Map2 {
        let at = |x, y| {
            let p = a.apply_point(Point3::new(x, y, 0.0));
            [p.x(), p.y()]
        };
        let m = a.matrix();
        Map2 {
            x: [m.x_axis.x, m.x_axis.y],
            y: [m.y_axis.x, m.y_axis.y],
            o: at(0.0, 0.0),
        }
    }
}

impl Map2 {
    pub fn apply(&self, p: P2) -> P2 {
        [0, 1].map(|i| self.x[i] * p[0] + self.y[i] * p[1] + self.o[i])
    }

    /// This one first, then `next`.
    pub fn then(&self, next: &Map2) -> Map2 {
        let turned = |v: P2| [0, 1].map(|i| next.x[i] * v[0] + next.y[i] * v[1]);
        Map2 {
            x: turned(self.x),
            y: turned(self.y),
            o: next.apply(self.o),
        }
    }

    /// The same map for places that count from `o` in the frame of this one.
    pub fn from_origin(&self, o: P2) -> Map2 {
        let was = self.apply(o);
        Map2 {
            o: [was[0] - o[0], was[1] - o[1]],
            ..*self
        }
    }
}

/// A place of a curve that a drag catches at.
#[derive(Copy, Clone, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Spot {
    End,
    Middle,
    Centre,
}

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
    /// The lines of all artwork.
    pub cells: Cells,
    /// The ends, middles and centres of the curves, with the curve of each.
    pub spots: Vec<(P2, Spot, u32)>,
    /// The box round each curve, by the pick index of the scene.
    pub boxes: Vec<Box2>,
}

impl Plane {
    pub fn new(scene: &SetupScene) -> Plane {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut points: Vec<P2> = Vec::new();
        let mut segs = Vec::new();
        let mut spots = Vec::new();
        let mut boxes = vec![box_of(&[]); scene.edge_ids.len()];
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
            let from = segs.len();
            segs.extend(lines_of(scene, i).map(|[a, b]| Seg { a, b, curve: i }));
            let own: Vec<P2> = segs[from..].iter().flat_map(|s| [s.a, s.b]).collect();
            boxes[i as usize] = box_of(&own);
            points.extend(own);
            if let Some(g) = scene.edge_geom.get(i as usize) {
                spots.extend(spots_of(g, &segs[from..]).map(|(p, k)| (p, k, i)));
            }
        }
        close(&mut pieces, &mut points);
        Plane {
            pieces,
            sheet: scene
                .stock
                .map(|b| [b.min[0], b.min[1], b.max[0], b.max[1]].map(f64::from)),
            cells: Cells::new(segs),
            spots,
            boxes,
        }
    }

    pub fn piece(&self, artwork: &str) -> Option<&Piece> {
        self.pieces.iter().find(|p| p.artwork == artwork)
    }

    /// Which of [`Plane::pieces`] has the curve `i`.
    pub fn piece_at(&self, i: u32) -> Option<usize> {
        let k = self.pieces.partition_point(|p| p.edges.end <= i);
        (self.pieces.get(k))
            .is_some_and(|p| p.edges.contains(&i))
            .then_some(k)
    }
}

/// The places of a curve that a drag catches at; `lines` draw it.
fn spots_of(g: &EdgeGeom, lines: &[Seg]) -> impl Iterator<Item = (P2, Spot)> + use<> {
    let flat = |p: &[f64; 3]| [p[0], p[1]];
    let half = |a: P2, b: P2| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0];
    let (a, b, middle, centre) = match g {
        EdgeGeom::Line { a, b } => {
            let (a, b) = (flat(a), flat(b));
            (a, b, Some(half(a, b)), None)
        }
        EdgeGeom::Circle {
            centre,
            radius,
            a,
            b,
            ..
        } => {
            // The lines have one length, so the middle one says where the
            // middle of the arc is, seen from its centre.
            let o = flat(centre);
            let on = |s: &Seg| half(s.a, s.b);
            let p = match lines.len() {
                0 => None,
                n if n % 2 == 1 => Some(on(&lines[n / 2])),
                n => Some(lines[n / 2].a),
            };
            let middle = p.map(|p| {
                let d = [p[0] - o[0], p[1] - o[1]];
                let k = radius / (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-12);
                [o[0] + k * d[0], o[1] + k * d[1]]
            });
            (flat(a), flat(b), middle, Some(o))
        }
        EdgeGeom::Curve { a, b, .. } => (flat(a), flat(b), None, None),
    };
    // A closed circle has no ends that anyone sees.
    let round = centre.is_some() && {
        let d = [a[0] - b[0], a[1] - b[1]];
        d[0].abs() + d[1].abs() < 1e-6
    };
    let ends = [(a, Spot::End), (b, Spot::End)];
    let middle = middle.map(|p| (p, Spot::Middle));
    (ends.into_iter().chain(middle).filter(move |_| !round))
        .chain(centre.map(|p| (p, Spot::Centre)))
}

/// The lines that curve `i` of `scene` is drawn with.
pub fn lines_of(scene: &SetupScene, i: u32) -> impl Iterator<Item = [P2; 2]> + '_ {
    let r = (scene.edges.ranges.get(i as usize)).map_or(0..0, |r| r[0] as usize..r[1] as usize);
    let at = |p: &[f32; 3]| [f64::from(p[0]), f64::from(p[1])];
    (scene.edges.points[r].as_chunks::<2>().0.iter()).map(move |s| [at(&s[0]), at(&s[1])])
}

/// The curve that the user sees at `p`, by its pick index. `maps` say where each
/// artwork of the plane is now, and `reach` how far from `p` a line may be.
pub fn hit(scene: &SetupScene, maps: &[Map2], p: P2, reach: f64) -> Option<u32> {
    let plane = &scene.plane;
    let still = |k: usize| maps.get(k).is_none_or(|m| *m == Map2::default());
    let all_still = (0..plane.pieces.len()).all(still);
    let gone = |i: u32| !all_still && !plane.piece_at(i).is_some_and(still);
    let mut best = plane.cells.nearest(p, reach, gone);
    if !all_still {
        for (k, piece) in plane.pieces.iter().enumerate().filter(|x| !still(x.0)) {
            for i in piece.edges.clone() {
                for l in lines_of(scene, i) {
                    let [a, b] = l.map(|q| maps[k].apply(q));
                    let far = Seg { a, b, curve: i }.far2(p).sqrt();
                    if far <= reach && best.is_none_or(|b| far <= b.1) {
                        best = Some((i, far));
                    }
                }
            }
        }
    }
    best.map(|b| b.0)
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
