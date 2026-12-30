// SPDX-License-Identifier: MIT OR Apache-2.0

//! The order of the passes that clear one area (#245): one place is cleared
//! completely before the next, so that the tool does not go round all of them
//! for every offset.
//!
//! **Offset rings.** A region that shrinks divides into parts. The loops of
//! one part at one offset, its outline and its holes, are a node of a tree;
//! below it are the parts that are left of it at the next offset. Inside out
//! a node is cut after all that is below it, outside in before it. Either way
//! one branch is finished before the next one starts, so a pass has at least
//! those passes behind it that its own part gave it when the rings were cut
//! one offset after the other over all parts.
//!
//! **Raster.** A line that meets a hole or a notch is in several pieces. A
//! piece is cut after the pieces of earlier lines that the tool also touches
//! from it. Pieces that are further apart than the tool is wide have nothing
//! to do with each other, and the nearest one is next.
//!
//! Where several are free, the nearest is next.

use super::Rings;
use crate::drive::areas;
use crate::path2::Path2;
use crate::region::{Inside, Loop2, Region2};
use crate::toolpath::Near;
use fluut_geom::Point2;
use fluut_model::resolve::WallPass;

/// Distances that differ by less than this are the same: the first is taken,
/// so that rounding does not decide.
const SAME: f64 = 1e-9;

/// The passes of one area, before they have an order.
#[derive(Debug)]
pub(crate) struct Passes {
    kind: Kind,
    /// The way round the area.
    wall: Vec<Path2>,
    place: WallPass,
}

#[derive(Debug)]
enum Kind {
    Rings { tree: Tree, inside_out: bool },
    Lines { pieces: Vec<Piece> },
}

/// A raster line: its place across the lines, and its pieces, each with its
/// ends along the line.
#[derive(Debug)]
pub(super) struct Line {
    pub off: f64,
    pub pieces: Vec<(f64, f64, Path2)>,
}

/// A piece of a raster line, and the pieces that are cut before it.
#[derive(Debug)]
struct Piece {
    path: Path2,
    after: Vec<usize>,
}

#[derive(Debug, Default)]
struct Node {
    paths: Vec<Path2>,
    below: Vec<usize>,
    /// The nodes under this one with nothing below them, itself if it has
    /// nothing: a range of [`Tree::leaves`].
    leaves: (usize, usize),
}

#[derive(Debug, Default)]
struct Tree {
    nodes: Vec<Node>,
    /// The nodes that are in no other.
    roots: Vec<usize>,
    leaves: Vec<usize>,
}

/// The loops of `r` by part: each outline with its holes.
fn parts(r: &Region2) -> Vec<Region2> {
    let mut out = areas(r);
    let held: usize = out.iter().map(|a| a.loops.len()).sum();
    if held < r.loops.len() {
        // A hole with no outline round it: a trace of an offset, but a pass.
        let held = |l: &&Loop2| out.iter().any(|a| a.loops.contains(l));
        let alone: Vec<Loop2> = r.loops.iter().filter(|l| !held(l)).cloned().collect();
        out.extend(alone.into_iter().map(|l| Region2 { loops: vec![l] }));
    }
    out
}

/// Which of `of` holds `part`, one ring further in.
fn holder(part: &Region2, of: &[(usize, Region2)]) -> Option<usize> {
    if let [(only, _)] = of {
        return Some(*only);
    }
    let p = part.loops.first()?.verts.first()?.p;
    let inside = of.iter().find(|(_, a)| {
        let (lo, hi) = a.bbox();
        let near = lo.x() <= p.x() && p.x() <= hi.x() && lo.y() <= p.y() && p.y() <= hi.y();
        near && a.contains(p) != Inside::Out
    });
    let nearest = || {
        of.iter().min_by(|a, b| {
            let d = |r: &Region2| r.boundary_distance(p);
            d(&a.1).total_cmp(&d(&b.1))
        })
    };
    inside.or_else(nearest).map(|(i, _)| *i)
}

impl Tree {
    /// The tree of `rings` without the first one, the way round the area.
    fn of(rings: &Rings, orient: impl Fn(&Loop2) -> Path2) -> Tree {
        let mut t = Tree::default();
        // The parts of the ring before, with the node each is in: its own, or
        // when it has no passes the one that holds it.
        const NONE: usize = usize::MAX;
        let mut outer: Vec<(usize, Region2)> = Vec::new();
        for (k, ring) in rings.iter().enumerate() {
            for (region, passes) in [(&ring.region, None), (&ring.half, Some(&ring.extra))] {
                if region.is_empty() {
                    continue;
                }
                let mut now = Vec::new();
                for part in parts(region) {
                    let up = holder(&part, &outer).unwrap_or(NONE);
                    let cut: Vec<Path2> = match passes {
                        // The first ring is the way round.
                        None if k == 0 => Vec::new(),
                        None => part.loops.iter().map(&orient).collect(),
                        Some(extra) => {
                            let own = part.loops.iter().filter(|l| extra.contains(l));
                            own.map(&orient).collect()
                        }
                    };
                    if cut.is_empty() {
                        now.push((up, part));
                        continue;
                    }
                    let i = t.nodes.len();
                    t.nodes.push(Node {
                        paths: cut,
                        ..Node::default()
                    });
                    match up {
                        NONE => t.roots.push(i),
                        up => t.nodes[up].below.push(i),
                    }
                    now.push((i, part));
                }
                outer = now;
            }
        }
        t.number();
        t
    }

    /// Fills in the leaves of every node. Not recursive: a tree can be as deep
    /// as there are rings.
    fn number(&mut self) {
        let mut open: Vec<(usize, bool)> = self.roots.iter().rev().map(|&r| (r, false)).collect();
        while let Some((i, seen)) = open.pop() {
            if seen {
                self.nodes[i].leaves.1 = self.leaves.len();
                continue;
            }
            self.nodes[i].leaves.0 = self.leaves.len();
            open.push((i, true));
            if self.nodes[i].below.is_empty() {
                self.leaves.push(i);
            }
            open.extend(self.nodes[i].below.iter().rev().map(|&b| (b, false)));
        }
    }

    /// How far it is from `q` to the first pass of the branch `i`.
    fn far(&self, i: usize, inside_out: bool, q: Point2, near: Near) -> f64 {
        let to = |n: usize| least(&self.nodes[n].paths, q, near);
        if !inside_out {
            return to(i);
        }
        let (a, b) = self.nodes[i].leaves;
        let far = self.leaves[a..b].iter().map(|&n| to(n));
        far.fold(f64::INFINITY, f64::min)
    }

    /// Takes the branch that is next from `q` out of `left`.
    fn next(
        &self,
        left: &mut Vec<usize>,
        inside_out: bool,
        q: Option<Point2>,
        near: Near,
    ) -> Option<usize> {
        if left.is_empty() {
            return None;
        }
        let k = match q {
            Some(q) if left.len() > 1 => {
                first_least(left.iter().map(|&i| self.far(i, inside_out, q, near)))
            }
            _ => 0,
        };
        Some(left.remove(k))
    }

    fn in_order(&self, inside_out: bool, near: Near, out: &mut Order) {
        // The branches that are begun, each with what is left below it.
        let mut open: Vec<(Option<usize>, Vec<usize>)> = vec![(None, self.roots.clone())];
        while let Some((i, left)) = open.last_mut() {
            if let Some(b) = self.next(left, inside_out, out.at, near) {
                if !inside_out {
                    out.nearest(&self.nodes[b].paths, near);
                }
                open.push((Some(b), self.nodes[b].below.clone()));
                continue;
            }
            if let (Some(i), true) = (*i, inside_out) {
                out.nearest(&self.nodes[i].paths, near);
            }
            open.pop();
        }
    }
}

/// The index of the first of the least values.
pub(crate) fn first_least(v: impl Iterator<Item = f64>) -> usize {
    let mut best = (0, f64::INFINITY);
    for (k, d) in v.enumerate() {
        if d < best.1 - SAME {
            best = (k, d);
        }
    }
    best.0
}

/// How far `q` is from the nearest of `paths`.
fn least(paths: &[Path2], q: Point2, near: Near) -> f64 {
    let far = paths.iter().map(|p| near(p, q).1);
    far.fold(f64::INFINITY, f64::min)
}

/// Passes in the order they are cut, and where the tool is after them.
struct Order {
    paths: Vec<Path2>,
    at: Option<Point2>,
}

impl Order {
    /// Adds the closed `paths`, the nearest next. A loop is begun, and left,
    /// at its point that is nearest to where the tool is.
    fn nearest(&mut self, paths: &[Path2], near: Near) {
        let mut left: Vec<&Path2> = paths.iter().collect();
        while !left.is_empty() {
            let k = match self.at {
                Some(q) if left.len() > 1 => first_least(left.iter().map(|p| near(p, q).1)),
                _ => 0,
            };
            let p = left.remove(k);
            self.at = Some(match self.at {
                Some(q) => p.at(near(p, q).0).0,
                None => p.end(),
            });
            self.paths.push(p.clone());
        }
    }
}

impl Passes {
    /// The rings of an area; `orient` gives a loop its direction.
    pub(super) fn rings(
        rings: &Rings,
        orient: impl Fn(&Loop2) -> Path2,
        inside_out: bool,
        place: WallPass,
    ) -> Passes {
        let wall = rings.first().map(|r| r.region.loops.iter());
        Passes {
            wall: wall.into_iter().flatten().map(&orient).collect(),
            kind: Kind::Rings {
                tree: Tree::of(rings, orient),
                inside_out,
            },
            place,
        }
    }

    /// The pieces of raster lines, line by line. `wide` is the diameter of
    /// the tool.
    pub(super) fn lines(lines: Vec<Line>, wide: f64, wall: Vec<Path2>, place: WallPass) -> Passes {
        let mut pieces: Vec<Piece> = Vec::new();
        // Of each piece its line and its ends.
        let mut ends: Vec<(f64, f64, f64)> = Vec::new();
        for Line { off, pieces: on } in lines {
            let before = ends.len();
            let from = ends.partition_point(|e| off - e.0 >= wide);
            for (t0, t1, path) in on {
                let touches = |&(o, s0, s1): &(f64, f64, f64)| {
                    let gap = (t0 - s1).max(s0 - t1).max(0.0);
                    gap * gap + (off - o) * (off - o) < wide * wide
                };
                let after = (from..before).filter(|&j| touches(&ends[j])).collect();
                pieces.push(Piece { path, after });
                ends.push((off, t0, t1));
            }
        }
        Passes {
            kind: Kind::Lines { pieces },
            wall,
            place,
        }
    }

    /// How far it is from `q` to the first pass.
    pub fn far(&self, q: Point2, near: Near) -> f64 {
        let wall = || least(&self.wall, q, near);
        let inner = match &self.kind {
            Kind::Rings { tree, inside_out } => {
                let far = tree
                    .roots
                    .iter()
                    .map(|&i| tree.far(i, *inside_out, q, near));
                far.fold(f64::INFINITY, f64::min)
            }
            Kind::Lines { pieces } => {
                let free = pieces.iter().filter(|p| p.after.is_empty());
                free.map(|p| end_of(&p.path, q).0)
                    .fold(f64::INFINITY, f64::min)
            }
        };
        match self.place {
            WallPass::First => wall(),
            WallPass::Last if inner.is_infinite() => wall(),
            _ => inner,
        }
    }

    /// The passes in the order to cut them, from the place `from` on. A closed
    /// one is for the caller to begin at its point nearest to the end of the
    /// one before.
    pub fn in_order(&self, from: Option<Point2>, near: Near) -> Vec<Path2> {
        let mut out = Order {
            paths: Vec::new(),
            at: from,
        };
        if self.place == WallPass::First {
            out.nearest(&self.wall, near);
        }
        match &self.kind {
            Kind::Rings { tree, inside_out } => tree.in_order(*inside_out, near, &mut out),
            Kind::Lines { pieces } => lines_in_order(pieces, &mut out),
        }
        if self.place == WallPass::Last {
            out.nearest(&self.wall, near);
        }
        out.paths
    }
}

/// How far `q` is from the nearer end of `p`, and whether that is its last.
fn end_of(p: &Path2, q: Point2) -> (f64, bool) {
    let (a, b) = (p.start().distance(q), p.end().distance(q));
    if b < a - SAME { (b, true) } else { (a, false) }
}

fn lines_in_order(pieces: &[Piece], out: &mut Order) {
    let mut waits: Vec<usize> = pieces.iter().map(|p| p.after.len()).collect();
    let mut then: Vec<Vec<usize>> = vec![Vec::new(); pieces.len()];
    for (i, p) in pieces.iter().enumerate() {
        p.after.iter().for_each(|&j| then[j].push(i));
    }
    // Those that can be cut now, in the order of the lines.
    let mut free: Vec<usize> = (0..pieces.len()).filter(|&i| waits[i] == 0).collect();
    while !free.is_empty() {
        let k = match out.at {
            Some(q) => first_least(free.iter().map(|&i| end_of(&pieces[i].path, q).0)),
            None => 0,
        };
        let i = free.remove(k);
        let path = &pieces[i].path;
        let back = out.at.is_some_and(|q| end_of(path, q).1);
        let path = if back { path.reversed() } else { path.clone() };
        out.at = Some(path.end());
        out.paths.push(path);
        for &j in &then[i] {
            waits[j] -= 1;
            if waits[j] == 0 {
                let at = free.partition_point(|&f| f < j);
                free.insert(at, j);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{area_passes, offset_rings};
    use super::*;
    use fluut_model::resolve::{CutDirection, OffsetOrder, PassLayout, Pattern, Pocket2d};

    /// Two rooms with a hole in one of them, joined by a passage.
    fn rooms() -> Region2 {
        Region2::rect(0.0, 0.0, 40.0, 40.0)
            .union(&Region2::rect(50.0, 0.0, 80.0, 30.0))
            .union(&Region2::rect(30.0, 10.0, 60.0, 14.0))
            .subtract(&Region2::circle(15.0, 22.0, 6.0))
    }

    /// Whatever the order, the passes are those that there were: each loop
    /// and each line once.
    #[test]
    fn no_pass_is_lost_or_cut_twice() {
        let a = rooms();
        let length = |v: &[Path2]| v.iter().map(Path2::length).sum::<f64>();
        let rings = offset_rings(&a, 1.5, 0.01, None);
        let loops: Vec<Path2> = rings.iter().flatten().map(Path2::from_loop).collect();
        let wall: f64 = a.perimeter();
        for pattern in [Pattern::Offset, Pattern::Raster] {
            for order in [OffsetOrder::InsideOut, OffsetOrder::OutsideIn] {
                for place in [None, Some(WallPass::First), Some(WallPass::None)] {
                    let pk = Pocket2d {
                        pattern,
                        offset_order: order,
                        wall_pass: place,
                        stepover: None,
                        step_down: None,
                        direction: CutDirection::Climb,
                        pass_angle_deg: 0.0,
                        shortest: false,
                        wall_allowance: 0.0,
                    };
                    let p = area_passes(&a, &pk, 1.5, 6.0, PassLayout::Even, 0.01, None);
                    for from in [None, Some(Point2::new(80.0, 0.0))] {
                        let got = p.in_order(from, Path2::closest);
                        let about = format!("{pattern:?} {order:?} {place:?} {from:?}");
                        let open: Vec<&Path2> = got.iter().filter(|p| !p.closed).collect();
                        let round = if place == Some(WallPass::None) {
                            0.0
                        } else {
                            wall
                        };
                        let want = match pattern {
                            Pattern::Offset => length(&loops) - wall + round,
                            Pattern::Raster => {
                                // Lines over the whole area, not quite 1.5 mm
                                // apart, with one along each end.
                                let n = open.iter().map(|p| p.length()).sum::<f64>();
                                let over = n * 40.0 / 27.0 / a.area();
                                assert!((0.98..1.06).contains(&over), "{about}: {over}");
                                n + round
                            }
                        };
                        assert!((length(&got) - want).abs() < 1e-6, "{about}");
                        for (i, p) in got.iter().enumerate() {
                            assert!(!got[..i].contains(p), "{about}: twice");
                        }
                        let first = &got[0];
                        if let Some(q) = from {
                            let d = if first.closed {
                                first.closest(q).1
                            } else {
                                first.start().distance(q)
                            };
                            assert!((d - p.far(q, Path2::closest)).abs() < 1e-9, "{about}");
                        }
                    }
                }
            }
        }
    }
}
