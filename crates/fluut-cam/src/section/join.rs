// SPDX-License-Identifier: MIT OR Apache-2.0

//! Joining the pieces of a section into closed chains.
//!
//! A piece ends where the plane crosses an edge of the body, and the piece of
//! the face on the other side of that edge ends at the same crossing. So
//! pieces are joined by the crossing they share, whatever the distance to
//! other ends is. Only the ends without such a partner are joined by
//! distance, the nearest first and none farther apart than a gap that comes
//! from how far the body's edges stand off its faces. Pieces were once joined
//! by distance alone, within 1000 times the tolerance that the file states,
//! and shorter ones passed over: 10 mm for a file that states 0.01 mm (#243).

use crate::chain::{Chain, Piece};
use crate::path2::{Path2, seg_reversed};
use crate::region::Seg2;
use fluut_geom::{Interval, Point2};
use std::collections::BTreeMap;

/// Ends this close are at the same place, mm.
const SAME: f64 = 1e-9;

/// A piece of a section, and the crossings of the plane with the body's edges
/// that it ends at.
#[derive(Debug, Clone)]
pub(super) struct Part {
    pub piece: Piece,
    pub nodes: [Option<usize>; 2],
}

impl Part {
    fn end(&self, side: usize) -> Point2 {
        let s = &self.piece.segs;
        if side == 0 { s[0].a } else { s[s.len() - 1].b }
    }

    fn length(&self) -> f64 {
        self.piece.segs.iter().map(|s| s.a.distance(s.b)).sum()
    }
}

/// The parts, none of them empty, joined into closed chains; `None` when a
/// part is left that is in none. Parts shorter than `gap` may be left out
/// where they are in the way of others: whether such a one lies on its face
/// is not certain. So may a spur of up to `spur`: a part that goes on past a
/// crossing where others meet, and ends nowhere. Where a curve runs along an
/// edge almost, it is not certain how far it is on the face.
pub(super) fn closed_chains(mut parts: Vec<Part>, gap: f64, spur: f64) -> Option<Vec<Chain>> {
    loop {
        let (partner, met) = partners(&parts, gap);
        let open: Vec<Point2> = (0..partner.len())
            .filter(|&e| partner[e].is_none())
            .map(|e| parts[e / 2].end(e % 2))
            .collect();
        if open.is_empty() {
            return Some(chains(&parts, &partner));
        }
        let n = parts.len();
        parts.retain(|p| {
            let near = |q: &Point2| (0..2).any(|side| p.end(side).distance(*q) <= gap);
            let ends_nowhere = match p.nodes {
                [Some(n), None] | [None, Some(n)] => met.get(&n).is_some_and(|m| *m > 2),
                _ => false,
            };
            p.length() >= if ends_nowhere { spur } else { gap } || !open.iter().any(near)
        });
        if parts.len() == n {
            return None;
        }
    }
}

/// The end that each end is joined to. End `2 k` is the start of part `k`
/// and `2 k + 1` its end. With it, how many ends each crossing has.
fn partners(parts: &[Part], gap: f64) -> (Vec<Option<usize>>, BTreeMap<usize, usize>) {
    let mut out = vec![None; 2 * parts.len()];
    let mut at: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for e in 0..out.len() {
        if let Some(n) = parts[e / 2].nodes[e % 2] {
            at.entry(n).or_default().push(e);
        }
    }
    for ends in at.values() {
        // More than two: the plane goes through a corner of the body, or a
        // part is there that should not be. The distance decides.
        if let &[a, b] = ends.as_slice() {
            out[a] = Some(b);
            out[b] = Some(a);
        }
    }
    let mut left: Vec<(Point2, usize)> = (0..out.len())
        .filter(|&e| out[e].is_none())
        .map(|e| (parts[e / 2].end(e % 2), e))
        .collect();
    left.sort_by(|a, b| a.0.x().total_cmp(&b.0.x()).then(a.1.cmp(&b.1)));
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, &(p, e)) in left.iter().enumerate() {
        for &(q, f) in left[i + 1..]
            .iter()
            .take_while(|(q, _)| q.x() - p.x() <= gap)
        {
            let d = p.distance(q);
            // A short part does not close on itself and vanish.
            if d <= gap && (e / 2 != f / 2 || parts[e / 2].length() > gap) {
                pairs.push((if d <= SAME { 0.0 } else { d }, e.min(f), e.max(f)));
            }
        }
    }
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0).then((a.1, a.2).cmp(&(b.1, b.2))));
    for (_, a, b) in pairs {
        if out[a].is_none() && out[b].is_none() {
            out[a] = Some(b);
            out[b] = Some(a);
        }
    }
    (out, at.into_iter().map(|(n, e)| (n, e.len())).collect())
}

/// The chains of parts that all have a partner at both ends. Each begins with
/// the first part not used yet and grows at its end or its start, by the part
/// that comes first.
fn chains(parts: &[Part], partner: &[Option<usize>]) -> Vec<Chain> {
    let mut used = vec![false; parts.len()];
    let mut out = Vec::new();
    for i in 0..parts.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let mut z = parts[i].piece.z;
        // Parts put on at the end, and at the start (the last one first),
        // with whether each runs backwards.
        let (mut after, mut before) = (vec![(i, false)], Vec::new());
        // The free ends of the chain.
        let (mut start, mut end) = (2 * i, 2 * i + 1);
        while let (Some(s), Some(e)) = (partner[start], partner[end]) {
            if e == start {
                break;
            }
            let k = if e / 2 <= s / 2 {
                after.push((e / 2, e % 2 == 1));
                end = e ^ 1;
                e / 2
            } else {
                before.push((s / 2, s % 2 == 0));
                start = s ^ 1;
                s / 2
            };
            used[k] = true;
            z = Interval {
                lo: z.lo.min(parts[k].piece.z.lo),
                hi: z.hi.max(parts[k].piece.z.hi),
            };
        }
        let mut segs: Vec<Seg2> = Vec::new();
        for &(k, back) in before.iter().rev().chain(&after) {
            let own = &parts[k].piece.segs;
            let n = segs.len();
            if back {
                segs.extend(own.iter().rev().map(seg_reversed));
            } else {
                segs.extend(own);
            }
            if n > 0 {
                segs[n].a = segs[n - 1].b;
            }
        }
        let n = segs.len();
        segs[n - 1].b = segs[0].a;
        out.push(Chain {
            path: Path2 { segs, closed: true },
            z,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(a: [f64; 2], b: [f64; 2], nodes: [Option<usize>; 2]) -> Part {
        let p = |q: [f64; 2]| Point2::new(q[0], q[1]);
        Part {
            piece: Piece {
                segs: vec![Seg2 {
                    a: p(a),
                    b: p(b),
                    bulge: 0.0,
                }],
                z: Interval { lo: 0.0, hi: 0.0 },
            },
            nodes,
        }
    }

    fn areas(c: &[Chain]) -> Vec<f64> {
        c.iter().map(|c| c.ccw_loop().area()).collect()
    }

    /// Two squares 1e-4 mm apart, with the gap ten times that: each piece goes
    /// on where its crossing is, not at the other square.
    #[test]
    fn a_shared_crossing_wins_over_the_distance() {
        let square = |x: f64, n: usize| {
            let c = [[x, 0.0], [x + 1.0, 0.0], [x + 1.0, 1.0], [x, 1.0]];
            (0..4).map(move |i| part(c[i], c[(i + 1) % 4], [Some(n + i), Some(n + (i + 1) % 4)]))
        };
        let parts: Vec<Part> = square(0.0, 0).chain(square(1.0001, 4)).collect();
        let c = closed_chains(parts, 1e-3, 5e-2).unwrap();
        assert_eq!(c.len(), 2);
        assert!(areas(&c).iter().all(|a| (a - 1.0).abs() < 1e-9));
    }

    /// Ends without a crossing join over a gap, and not over more.
    #[test]
    fn a_gap_closes_and_a_hole_does_not() {
        let parts = |g: f64| {
            vec![
                part([0.0, 0.0], [1.0, 0.0], [None, None]),
                part([1.0 + g, 0.0], [1.0, 1.0], [None, Some(1)]),
                part([0.0, 0.0], [1.0, 1.0], [None, Some(1)]),
            ]
        };
        let c = closed_chains(parts(5e-4), 1e-3, 5e-2).unwrap();
        assert!((areas(&c)[0] - 0.5).abs() < 1e-3);
        assert!(closed_chains(parts(2e-3), 1e-3, 5e-2).is_none());
    }

    /// A short part too many is left out, one that is needed stays, and a
    /// longer one that belongs to nothing is not passed over.
    #[test]
    fn only_parts_shorter_than_the_gap_are_left_out() {
        let l = 5e-4;
        let mut parts = vec![
            part([0.0, 0.0], [1.0, 0.0], [Some(0), Some(1)]),
            part([1.0, 0.0], [1.0, l], [Some(1), Some(2)]),
            part([1.0, l], [0.0, 1.0], [Some(2), Some(3)]),
            part([0.0, 1.0], [0.0, 0.0], [Some(3), Some(0)]),
        ];
        assert_eq!(
            closed_chains(parts.clone(), 1e-3, 5e-2).unwrap()[0]
                .path
                .segs
                .len(),
            4
        );
        parts.push(part([1.0, l], [1.0, 2.0 * l], [Some(2), None]));
        let c = closed_chains(parts.clone(), 1e-3, 5e-2).unwrap();
        assert!((areas(&c)[0] - 0.5).abs() < 1e-3);
        // One that goes on past a crossing by more, and ends nowhere.
        parts.push(part([0.0, 1.0], [0.0, 1.02], [Some(3), None]));
        let c = closed_chains(parts.clone(), 1e-3, 5e-2).unwrap();
        assert!((areas(&c)[0] - 0.5).abs() < 1e-3);
        parts.push(part([3.0, 0.0], [3.0, 0.02], [None, None]));
        assert!(closed_chains(parts, 1e-3, 5e-2).is_none());
    }
}
