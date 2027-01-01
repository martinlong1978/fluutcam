// SPDX-License-Identifier: MIT OR Apache-2.0

//! 3-D roughing over picked faces (D15b §4, #241): where the tool centre goes
//! at each level so that the stock over the faces is cleared, and next to
//! nothing else.
//!
//! S is what the faces cover seen from above. At a level the tool centre is
//! free in F(z), what the part above the level leaves. F gets smaller from
//! level to level going down.
//!
//! 1. Centres in F as deep in S as the tool radius cut nothing beside S. They
//!    are taken first. What they leave over the faces (a corner, or a ledge
//!    beside a wall that keeps the tool off) gets the centres in F within the
//!    radius of it that are deepest in S, in steps of a quarter of the radius,
//!    until nothing is left that some centre in F reaches.
//! 2. A wall that begins at a lower level can push the tool out of S there.
//!    The levels above must have cut that place too, or the tool would go
//!    through all their steps at once. So a level gets the centres of the one
//!    below it as well, and clears what the tool sweeps there. They are in its
//!    F, as F only shrinks downwards.

use crate::drive::areas;
use crate::region::Region2;

/// Steps from the radius inside S to the radius outside it.
const STEPS: usize = 8;

/// The area over the picked faces, prepared for every level.
pub(super) struct OverFaces {
    /// S, a little larger ([`OverFaces::new`]).
    pub area: Region2,
    /// S grown by each step, from minus to plus the radius.
    grown: Vec<Region2>,
    r: f64,
    tol: f64,
}

/// One level.
pub(super) struct Over {
    /// Where the tool centre goes.
    pub centres: Region2,
    /// Where material has to go: over the faces, and wherever the tool goes at
    /// a lower level.
    pub goal: Region2,
}

impl OverFaces {
    /// For the outline `shadow` of the faces seen from above and a tool of
    /// radius `r` that may go `into` the faces beside them (negative stock to
    /// leave). `None` when the outline is nowhere wider than twice the
    /// tolerance `tol`.
    pub fn new(shadow: &Region2, r: f64, into: f64, tol: f64) -> Option<OverFaces> {
        let core = shadow.offset(-tol);
        if core.is_empty() {
            return None;
        }
        // Where a wall stands on the edge of S, the centres beside the wall and
        // those at the radius inside S are the same line, each within the
        // tolerance. A little room lets the wall decide.
        let area = core.offset(3.0 * tol + into.max(0.0));
        let by = |k: usize| area.offset(r * (2.0 * k as f64 / STEPS as f64 - 1.0));
        Some(OverFaces {
            grown: (0..=STEPS).map(by).collect(),
            area,
            r,
            tol,
        })
    }

    /// Where a centre can be of use at all, with some room.
    pub fn window(&self) -> Region2 {
        self.area.offset(1.1 * self.r)
    }

    /// `r` without what is narrower than about twice `by`.
    fn opened(r: &Region2, by: f64) -> Region2 {
        let core = r.offset(-by);
        if core.is_empty() {
            core
        } else {
            core.offset(by)
        }
    }

    /// The centres of rule 1 for one level, without small pieces left out.
    /// Those of two steps would only touch, as what one leaves is a radius from
    /// its centres. Here they overlap, so that the tool goes into a corner
    /// without an entry of its own.
    pub fn centres(&self, free: &Region2) -> Region2 {
        self.reaching(free, 0.125 * self.r).intersect(free)
    }

    /// A region whose part in `free` is the centres of rule 1. Those of two
    /// steps overlap by `lap`.
    fn reaching(&self, free: &Region2, lap: f64) -> Region2 {
        let mut go = self.grown[0].clone();
        let mut centres = go.intersect(free);
        let goal = self.area.intersect(&free.offset(self.r));
        for grown in &self.grown[1..] {
            let left = Self::opened(&goal.subtract(&centres.offset(self.r)), self.tol);
            if left.is_empty() {
                break;
            }
            let more = grown.intersect(&left.offset(self.r + lap));
            if more.is_empty() {
                continue;
            }
            go = go.union(&more);
            centres = go.intersect(free);
        }
        go
    }

    /// The levels, for the places `free` where the tool centre may be at each,
    /// the highest first.
    pub fn levels(
        &self,
        free: impl ExactSizeIterator<Item = Region2> + DoubleEndedIterator,
    ) -> Vec<Over> {
        let mut out: Vec<Over> = Vec::with_capacity(free.len());
        for free in free.rev() {
            let mut go = self.reaching(&free, 0.0);
            let mut centres = go.intersect(&free);
            let mut goal = self.area.clone();
            if let Some(low) = out.last() {
                let more = Self::opened(&low.centres.subtract(&centres), 0.1 * self.tol);
                if !more.is_empty() {
                    // A little larger, so that no slit is left beside it.
                    go = go.union(&more.offset(0.2 * self.tol));
                    centres = go.intersect(&free);
                }
                goal = goal.union(&low.centres.offset(self.r));
            }
            centres = Region2 {
                loops: (areas(&centres).into_iter())
                    .filter(|a| a.area() > self.tol * self.tol)
                    .flat_map(|a| a.loops)
                    .collect(),
            };
            out.push(Over { centres, goal });
        }
        out.reverse();
        out
    }
}
