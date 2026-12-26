// SPDX-License-Identifier: MIT OR Apache-2.0

//! What cutting parts out of a flat sheet needs of `contour_2d` (D19 §4.4):
//! which curve holds which, the order that follows from it, where automatic
//! tabs may be, and whether the finished path keeps out of the parts.

use crate::chain::Chain;
use crate::drive::place;
use crate::leads::drop_spacing;
use crate::path2::{Path2, seg_tangent};
use crate::region::{Inside, Loop2, Region2, Seg2};
use fluut_geom::{Point2, Point3};
use fluut_model::Diagnostic;
use fluut_path::{Segment, ToolpathResult};

/// Slack of the boxes of curves, mm.
const BOX: f64 = 0.1;

/// A closed curve as a loop, with its area and its box.
type Closed = (Loop2, f64, (Point2, Point2));

/// How the picked curves lie in each other.
#[derive(Debug)]
pub(crate) struct Nesting {
    /// The curve that holds each one directly.
    holder: Vec<Option<usize>>,
    /// How many curves hold each one.
    pub depth: Vec<usize>,
    /// 0 for a curve that holds none, else one more than the highest of
    /// those it holds.
    rank: Vec<usize>,
}

impl Nesting {
    pub fn of(chains: &[Chain]) -> Nesting {
        let loops: Vec<Option<Closed>> = chains
            .iter()
            .map(|c| {
                c.path.closed.then(|| {
                    let l = c.ccw_loop();
                    let a = l.area().abs();
                    let r = Region2 {
                        loops: vec![l.clone()],
                    };
                    (l, a, r.bbox())
                })
            })
            .collect();
        // Only a larger curve holds one, so two that cross cannot hold each
        // other.
        let holds = |o: usize, i: usize| -> bool {
            let Some((outer, area, (lo, hi))) = &loops[o] else {
                return false;
            };
            if o == i {
                return false;
            }
            match &loops[i] {
                // By the boxes first: a drawing can have many curves.
                Some((l, a, (from, to))) => {
                    (*area > *a || (*area == *a && o < i))
                        && from.x() >= lo.x() - BOX
                        && from.y() >= lo.y() - BOX
                        && to.x() <= hi.x() + BOX
                        && to.y() <= hi.y() + BOX
                        && place(l, outer) == Inside::In
                }
                None => {
                    let mid = chains[i].path.at(0.5 * chains[i].path.length()).0;
                    let r = Region2 {
                        loops: vec![outer.clone()],
                    };
                    r.contains(mid) == Inside::In
                }
            }
        };
        let n = chains.len();
        let holders: Vec<Vec<usize>> = (0..n)
            .map(|i| (0..n).filter(|&o| holds(o, i)).collect())
            .collect();
        let area = |i: usize| loops[i].as_ref().map_or(0.0, |l| l.1);
        let holder: Vec<Option<usize>> = holders
            .iter()
            .map(|h| {
                h.iter()
                    .copied()
                    .min_by(|&a, &b| area(a).total_cmp(&area(b)).then(b.cmp(&a)))
            })
            .collect();
        let depth = holders.iter().map(Vec::len).collect();
        // The smallest first: a holder is larger than what it holds.
        let mut by_size: Vec<usize> = (0..n).collect();
        by_size.sort_by(|&a, &b| area(a).total_cmp(&area(b)).then(b.cmp(&a)));
        let mut rank = vec![0; n];
        for &i in &by_size {
            for &o in &holders[i] {
                rank[o] = rank[o].max(rank[i] + 1);
            }
        }
        Nesting {
            holder,
            depth,
            rank,
        }
    }

    /// The curves in groups that can be cut level by level: what a curve
    /// holds is in an earlier group. Without curves in curves, one group.
    pub fn groups(&self) -> Vec<Vec<usize>> {
        let top = self.rank.iter().copied().max().unwrap_or(0);
        (0..=top)
            .map(|r| {
                (0..self.rank.len())
                    .filter(|&i| self.rank[i] == r)
                    .collect()
            })
            .collect()
    }

    /// The curves one by one, each after all that it holds, those of one
    /// part together.
    pub fn one_by_one(&self) -> Vec<usize> {
        fn visit(n: &Nesting, i: usize, out: &mut Vec<usize>) {
            for j in 0..n.holder.len() {
                if n.holder[j] == Some(i) {
                    visit(n, j, out);
                }
            }
            out.push(i);
        }
        let mut out = Vec::new();
        for i in 0..self.holder.len() {
            if self.holder[i].is_none() {
                visit(self, i, &mut out);
            }
        }
        out
    }
}

/// The curve of those that `may` take one that is nearest to `p`.
pub(crate) fn nearest(chains: &[Chain], p: Point2, may: impl Fn(&Chain) -> bool) -> Option<usize> {
    (0..chains.len())
        .filter(|&i| may(&chains[i]))
        .map(|i| (i, chains[i].path.closest(p).1))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|a| a.0)
}

/// A turn at a joint of more than this is a corner: the cosine of 10°.
const CORNER: f64 = 0.984_807_753;
/// An arc that turns further than this (15°, as a bulge) can be a small one.
const ARC: f64 = 0.065_543;

/// The radius of an arc.
fn radius(s: &Seg2) -> f64 {
    s.a.distance(s.b) * (1.0 + s.bulge * s.bulge) / (4.0 * s.bulge.abs())
}

/// The stretches of `path`, by length along it, within `margin` of a corner
/// or of an arc with a radius below `margin`.
fn bends(path: &Path2, margin: f64) -> Vec<(f64, f64)> {
    let mut out = Vec::new();
    let mut at = 0.0;
    let n = path.segs.len();
    for (i, s) in path.segs.iter().enumerate() {
        let end = at + s.length();
        if s.bulge.abs() > ARC && radius(s) < margin {
            out.push((at - margin, end + margin));
        }
        if i + 1 < n || path.closed {
            let next = &path.segs[(i + 1) % n];
            if seg_tangent(s, 1.0).dot(seg_tangent(next, 0.0)) < CORNER {
                out.push((end - margin, end + margin));
            }
        }
        at = end;
    }
    out
}

/// Where automatic tabs go.
#[derive(Debug, Default)]
pub(crate) struct Places {
    /// Arc lengths on the curve.
    pub at: Vec<f64>,
    /// Some are at a corner or a small arc, since the curve has no other
    /// place.
    pub at_a_bend: bool,
}

/// The places near `nominal` on `path` for tabs that keep `margin` off
/// corners and small arcs, and `apart` from each other (D19 §4.4). One that
/// finds no place is left out.
pub(crate) fn tab_places(path: &Path2, nominal: &[f64], margin: f64, apart: f64) -> Places {
    let len = path.length();
    let bends = bends(path, margin);
    let bent = |s: f64| {
        let turns: &[f64] = if path.closed {
            &[-len, 0.0, len]
        } else {
            &[0.0]
        };
        bends
            .iter()
            .any(|&(lo, hi)| turns.iter().any(|t| s + t > lo + 1e-9 && s + t < hi - 1e-9))
    };
    let step = (0.05f64).max(len / 4000.0);
    let count = if path.closed {
        (0.5 * len / step).ceil() as usize
    } else {
        (len / step).ceil() as usize
    };
    // Whether there is a place without a bend at all.
    let any = (0..(len / step).ceil() as usize).any(|k| !bent(k as f64 * step));
    let mut out = Places {
        at: Vec::new(),
        at_a_bend: false,
    };
    for &s in nominal {
        let free = |v: f64, at: &[f64]| {
            at.iter().all(|&o| {
                let d = (v - o).abs();
                let d = if path.closed { d.min(len - d) } else { d };
                d >= apart - 1e-9
            })
        };
        let found = (0..=count).find_map(|k| {
            let d = k as f64 * step;
            [s + d, s - d].into_iter().find_map(|v| {
                let v = if path.closed {
                    v.rem_euclid(len)
                } else if (0.0..=len).contains(&v) {
                    v
                } else {
                    return None;
                };
                ((!any || !bent(v)) && free(v, &out.at)).then_some(v)
            })
        });
        if let Some(v) = found {
            out.at_a_bend |= !any;
            out.at.push(v);
        }
    }
    out
}

/// The closed curves as the outlines of parts: inside an odd number of them
/// is a part, inside none or an even number is waste.
#[derive(Debug)]
pub(crate) struct Parts {
    curves: Vec<(Path2, Region2, (Point2, Point2))>,
}

impl Parts {
    pub fn of(chains: &[Chain]) -> Parts {
        Parts {
            curves: chains
                .iter()
                .filter(|c| c.path.closed)
                .map(|c| {
                    let r = Region2 {
                        loops: vec![c.ccw_loop()],
                    };
                    let b = r.bbox();
                    (c.path.clone(), r, b)
                })
                .collect(),
        }
    }

    /// How far `p` is from the nearest curve, no more than `limit`.
    fn distance(&self, p: Point2, limit: f64) -> f64 {
        self.curves.iter().fold(limit, |best, (path, _, (lo, hi))| {
            let x = (lo.x() - p.x()).max(p.x() - hi.x()).max(0.0);
            let y = (lo.y() - p.y()).max(p.y() - hi.y()).max(0.0);
            if x.max(y) >= best {
                best
            } else {
                best.min(path.closest(p).1)
            }
        })
    }

    fn in_a_part(&self, p: Point2) -> bool {
        let count = self
            .curves
            .iter()
            .filter(|(_, r, (lo, hi))| {
                p.x() >= lo.x()
                    && p.x() <= hi.x()
                    && p.y() >= lo.y()
                    && p.y() <= hi.y()
                    && r.contains(p) == Inside::In
            })
            .count();
        count % 2 == 1
    }

    /// The deepest that a round tool of radius `r` goes into a part, on any
    /// move of `result` below `top`, if more than `tol`: how far, and where.
    pub fn cut_into(
        &self,
        result: &ToolpathResult,
        r: f64,
        top: f64,
        tol: f64,
        check: &dyn Fn(),
    ) -> Option<(f64, Point2)> {
        let step = drop_spacing(r, tol);
        let mut worst: Option<(f64, Point2)> = None;
        for s in result.segments() {
            let (Some(a), Some(b)) = (s.start(), s.end()) else {
                continue;
            };
            let (a, b) = (a.xyz, b.xyz);
            if a.z().min(b.z()) >= top - 1e-9 {
                continue;
            }
            check();
            // An arc, or a helix: its centre, axis and turn.
            let round = match *s {
                Segment::Arc {
                    centre,
                    normal,
                    sweep,
                    ..
                }
                | Segment::Helix {
                    centre,
                    normal,
                    sweep,
                    ..
                } => {
                    let n = normal.get();
                    let from = a - centre;
                    Some((
                        centre,
                        n,
                        from - n * from.dot(n),
                        [from.dot(n), (b - centre).dot(n)],
                        sweep,
                    ))
                }
                _ => None,
            };
            let len = match round {
                Some((_, _, u, _, sweep)) => u.length() * sweep.abs(),
                None => a.distance(b),
            };
            let at = |t: f64| -> Point3 {
                match round {
                    Some((centre, n, u, [h0, h1], sweep)) => {
                        let (si, co) = libm::sincos(sweep * t);
                        centre + n * (h0 + (h1 - h0) * t) + u * co + n.cross(u) * si
                    }
                    None => a.lerp(b, t),
                }
            };
            let mut along = 0.0;
            let mut first = true;
            loop {
                let t = if len > 0.0 { along / len } else { 1.0 };
                let q = at(t);
                let mut free = 0.0;
                if q.z() < top - 1e-9 {
                    let p = Point2::new(q.x(), q.y());
                    let d = self.distance(p, r + 8.0 * step);
                    // A way that does not cross a curve cannot leave the
                    // waste, so the side is asked for once.
                    let into = if first && self.in_a_part(p) {
                        r + d
                    } else {
                        r - d
                    };
                    first = false;
                    if into > tol && worst.is_none_or(|w| into > w.0) {
                        worst = Some((into, p));
                    }
                    free = d - r;
                }
                if along >= len {
                    break;
                }
                along = (along + free.max(step)).min(len);
            }
        }
        worst
    }
}

/// `cam.contour_2d.part_cut`.
pub(crate) fn part_cut(into: f64, at: Point2) -> Diagnostic {
    Diagnostic::error(
        "cam.contour_2d.part_cut",
        format!(
            "the tool would cut {into:.3} mm into a part, at ({:.3}, {:.3}): move the curves \
             farther apart, use a smaller tool or set a side by hand",
            at.x(),
            at.y()
        ),
    )
}
