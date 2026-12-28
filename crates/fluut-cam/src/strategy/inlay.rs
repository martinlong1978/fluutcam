// SPDX-License-Identifier: MIT OR Apache-2.0

//! The two halves of a V inlay (D19 §4.6): a pocket, and a plug that is
//! turned over and glued into it.
//!
//! All follows from one shape S and one V tool with half angle α and a flat
//! tip of radius Rt. Heights `h` are measured down from the surface of the
//! *pocket* sheet; `t` is tan α.
//!
//! **Pocket.** The V-carving of S down to the depth Dp. A tip of radius Rt
//! that stays in S reaches, at the height `h`, what a disc of radius Rt can
//! reach in S made smaller by `h·t`: that region opened by Rt
//! ([`Fit::hole_at`]).
//!
//! **Plug.** Its face lies at `h = Dp − g`, with the glue gap g. It is the
//! V-carving of what is round S, with walls that go through the edge of S at
//! the depth `Dp − g` below the face. The cone touches an edge of S at `h = 0`
//! and is wider by `h·t` further towards the face, so what is left at `h` is S
//! made smaller by `h·t`: the hole of a pointed tool, and more than the hole
//! of one with a flat tip.
//!
//! **Flat tip.** Two things make the halves fit:
//!
//! 1. Both use S with its inside corners rounded by Rt ([`Fit::shape`]). The
//!    tool goes round the *outside* of the plug, and cannot make them sharper.
//! 2. The ridge pass ([`Fit::ridge`]). At `h` the plug has too much where no
//!    disc of radius Rt fits into S made smaller by `h·t`. A point p of the
//!    middle line of S with the clearance ρ holds a disc of radius ρ − h·t
//!    there, and that is too much when ρ < Rt + h·t. With the tip at the
//!    height (ρ − Rt)/t, and at 0 for ρ < Rt, the cone has the radius
//!    2·Rt + h·t − ρ at `h`, or Rt + h·t. Both are at least ρ − h·t. So all
//!    that is too much goes, whatever the shape.
//!
//!    It takes little more than that: a point q that the ridge pass cuts at
//!    `h` has a clearance of less than 2·Rt + h·t, because the clearance
//!    changes by no more than the distance. The pocket is at most ρ(q)/t deep
//!    there. So no gap is deeper than 2·Rt/t.

use super::vcarve::Walls;
use crate::region::Region2;

/// The numbers of an inlay that its shape does not depend on, mm.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Fit {
    /// Of the half angle of the V tool.
    pub tan: f64,
    /// The radius of its flat tip.
    pub tip: f64,
    pub pocket_depth: f64,
    /// Between the floor of the pocket and the face of the plug.
    pub glue_gap: f64,
    /// Between the two sheets.
    pub surface_gap: f64,
}

impl Fit {
    /// How deep the face of the plug lies in the pocket: the height of the
    /// walls that touch.
    pub fn face(&self) -> f64 {
        self.pocket_depth - self.glue_gap
    }

    /// How deep the plug is cut, from its face.
    pub fn plug_depth(&self) -> f64 {
        self.face() + self.surface_gap
    }

    /// The carving of S that makes the pocket.
    #[expect(dead_code, reason = "the toolpaths follow")]
    pub(crate) fn pocket(&self) -> Walls {
        Walls {
            tan: self.tan,
            tip: self.tip,
            edge: 0.0,
            limit: self.pocket_depth,
        }
    }

    /// The carving of what is round S that makes the plug, from its face.
    #[expect(dead_code, reason = "the toolpaths follow")]
    pub(crate) fn plug(&self) -> Walls {
        Walls {
            tan: self.tan,
            tip: self.tip,
            edge: self.face(),
            limit: self.plug_depth(),
        }
    }

    /// The artwork as both halves can have it: its inside corners are as
    /// round as the tip.
    pub fn shape(&self, artwork: &Region2) -> Region2 {
        if self.tip <= 0.0 {
            return artwork.clone();
        }
        artwork.offset(self.tip).offset(-self.tip)
    }

    /// The depth of the tip below the face of the plug at a point of the
    /// middle line of the plug with the clearance `rho`: it cuts off what the
    /// pocket is not deep enough for.
    pub fn ridge(&self, rho: f64) -> f64 {
        (self.face() - (rho - self.tip) / self.tan).clamp(0.0, self.face())
    }

    /// The clearance from which on the pocket is deep enough for all of the
    /// plug, and the ridge pass has nothing to do.
    pub fn clear_of_ridge(&self) -> f64 {
        self.tip + self.face() * self.tan
    }

    /// The hole of the pocket at the height `h`, for `shape` from
    /// [`Fit::shape`].
    pub fn hole_at(&self, shape: &Region2, h: f64) -> Region2 {
        let centres = shape.offset(-(h * self.tan + self.tip));
        if self.tip <= 0.0 {
            return centres;
        }
        centres.offset(self.tip)
    }

    /// The plug at the height `h` before the ridge pass.
    pub fn plug_at(&self, shape: &Region2, h: f64) -> Region2 {
        shape.offset(-h * self.tan)
    }
}

#[cfg(test)]
mod tests;
