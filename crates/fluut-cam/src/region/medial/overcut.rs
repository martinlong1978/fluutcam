// SPDX-License-Identifier: MIT OR Apache-2.0

//! An independent check of paths along the axis: do the discs a V tool
//! covers stay inside the shape? It uses the boundary segments only, none
//! of the axis code.

use super::{Grid, bbox_of};
use crate::region::{Region2, Seg2, seg_distance};
use fluut_geom::Point2;

/// Steps of the search for the worst point beside one segment.
const STEPS: usize = 40;

/// The point of `paths` whose disc reaches farthest over the boundary of
/// `region`, and how far, when that is more than `allow`. The paths are
/// polylines of centres and radii, both linear between the points.
pub fn overcut(
    region: &Region2,
    paths: &[Vec<(Point2, f64)>],
    allow: f64,
) -> Option<(Point2, f64)> {
    if region.is_empty() {
        return None;
    }
    let segs: Vec<Seg2> = region.segs().collect();
    let (lo, hi) = region.bbox();
    let grid = Grid::new(segs.iter().map(bbox_of), lo, hi);
    let mut stamp = vec![0u32; segs.len()];
    let mut epoch = 0u32;
    let mut worst: Option<(Point2, f64)> = None;
    for w in paths.iter().flat_map(|p| p.windows(2)) {
        let ((a, ra), (b, rb)) = (w[0], w[1]);
        let r = ra.max(rb);
        let low = Point2::new(a.x().min(b.x()) - r, a.y().min(b.y()) - r);
        let high = Point2::new(a.x().max(b.x()) + r, a.y().max(b.y()) + r);
        epoch = epoch.wrapping_add(1);
        if epoch == 0 {
            stamp.fill(0);
            epoch = 1;
        }
        for i in grid.query(low, high, &mut stamp, epoch) {
            let at = |t: f64| a + (b - a) * t;
            let over = |t: f64| ra + (rb - ra) * t - seg_distance(&segs[i], at(t));
            // `over` changes by at most this from the middle to an end.
            let change = 0.5 * (a.distance(b) + (rb - ra).abs());
            if over(0.5) + change <= allow {
                continue;
            }
            let (t, o) = highest(over, if segs[i].is_line() { 1 } else { 16 });
            if o > allow && worst.is_none_or(|w| o > w.1) {
                worst = Some((at(t), o));
            }
        }
    }
    worst
}

/// The highest value of `f` on [0, 1] and where it is: the best of `n`
/// intervals, then a golden section search beside it. Exact for a concave
/// `f`, which the distance to a straight segment gives.
fn highest(f: impl Fn(f64) -> f64, n: usize) -> (f64, f64) {
    let mut best = (0.0, f(0.0));
    let better = |b: (f64, f64), t: f64, v: f64| if v > b.1 { (t, v) } else { b };
    for i in 1..=n {
        let t = i as f64 / n as f64;
        best = better(best, t, f(t));
    }
    let h = 1.0 / n as f64;
    let (mut a, mut b) = ((best.0 - h).max(0.0), (best.0 + h).min(1.0));
    const G: f64 = 0.618_033_988_749_894_9;
    let (mut c, mut d) = (b - G * (b - a), a + G * (b - a));
    let (mut fc, mut fd) = (f(c), f(d));
    for _ in 0..STEPS {
        if fc > fd {
            (b, d, fd) = (d, c, fc);
            c = b - G * (b - a);
            fc = f(c);
        } else {
            (a, c, fc) = (c, d, fd);
            d = a + G * (b - a);
            fd = f(d);
        }
    }
    best = better(best, c, fc);
    better(best, d, fd)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(x: f64, y: f64) -> Point2 {
        Point2::new(x, y)
    }

    #[test]
    fn finds_the_worst_place_between_points() {
        // Straight between two points past a reflex corner at (5, 2).
        let l = Region2::polygon(&[(0.0, 0.0), (10.0, 0.0), (10.0, 4.0), (5.0, 2.0), (0.0, 4.0)]);
        let ok = vec![vec![(p(2.0, 1.0), 1.0), (p(8.0, 1.0), 1.0)]];
        assert_eq!(overcut(&l, &ok, 1e-6), None);
        let bad = vec![vec![(p(2.0, 1.5), 1.0), (p(8.0, 1.5), 1.0)]];
        let (q, o) = overcut(&l, &bad, 1e-6).unwrap();
        assert!((q.x() - 5.0).abs() < 1e-6 && (o - 0.5).abs() < 1e-9);
        assert_eq!(overcut(&l, &bad, 0.6), None);
    }

    #[test]
    fn arcs_and_holes() {
        let ring = Region2::circle(0.0, 0.0, 10.0).with_hole(&Region2::circle(0.0, 0.0, 4.0));
        let ok = vec![vec![(p(7.0, 0.0), 3.0), (p(7.0, 0.01), 3.0)]];
        assert_eq!(overcut(&ring, &ok, 1e-4), None);
        // A long chord passes nearer the hole in its middle.
        let bad = vec![vec![(p(6.0, -3.6), 3.0), (p(6.0, 3.6), 3.0)]];
        let (q, o) = overcut(&ring, &bad, 1e-4).unwrap();
        assert!(q.y().abs() < 1e-6 && (o - 1.0).abs() < 1e-9);
    }

    #[test]
    fn nothing_to_check() {
        assert_eq!(overcut(&Region2::empty(), &[], 0.0), None);
        let sq = Region2::rect(0.0, 0.0, 1.0, 1.0);
        assert_eq!(overcut(&sq, &[vec![]], 0.0), None);
    }
}
