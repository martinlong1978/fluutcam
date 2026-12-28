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

use super::pocket_2d::inside;
use super::vcarve::Walls;
use crate::chain::{Chain, chain_pieces};
use crate::copies::{Use, distinct};
use crate::drive::{areas, curve_pieces, nest};
use crate::geometry::SetupGeometry;
use crate::region::{Inside, Region2, Seg2};
use fluut_geom::Point2;
use fluut_model::Diagnostic;
use fluut_model::params::{PValue, Params};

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
    pub(crate) fn pocket(&self) -> Walls {
        Walls {
            tan: self.tan,
            tip: self.tip,
            edge: 0.0,
            limit: self.pocket_depth,
        }
    }

    /// The carving of what is round S that makes the plug, from its face.
    pub(crate) fn plug(&self) -> Walls {
        Walls {
            tan: self.tan,
            tip: self.tip,
            edge: self.face(),
            limit: self.plug_depth(),
        }
    }

    /// The ridge pass as a carving of S that is cut upside down: its depth
    /// below the face of the pocket is what the tip stays above the lowest
    /// point of the pass.
    pub(crate) fn pocket_to_face(&self) -> Walls {
        Walls {
            limit: self.face(),
            ..self.pocket()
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

/// What a toolpath of an inlay cuts.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Step {
    /// The hole, by the V tool; or its floor, by an end mill.
    Pocket,
    /// The walls and the floor round the plug, by the V tool; or the floor
    /// alone, by an end mill.
    Plug,
    /// What stands too high on the plug, by the V tool.
    Ridge,
}

/// The inlay that a toolpath is a part of. Its picked curves are the artwork,
/// and this says what is made of them: the plug has them mirrored already.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct InlayCut {
    pub fit: Fit,
    pub step: Step,
    /// How wide the floor round the plug is, from the artwork.
    pub border: f64,
    /// Other tools cleared the floor: the V tool need not go along the border.
    pub cleared: bool,
}

impl InlayCut {
    pub(crate) fn walls(&self) -> Walls {
        match self.step {
            Step::Pocket => self.fit.pocket(),
            Step::Plug => self.fit.plug(),
            Step::Ridge => self.fit.pocket_to_face(),
        }
    }

    /// The region that the V tool carves for the `artwork`. Round a plug it
    /// is larger than the border by the foot of its wall, so that the floor
    /// is flat up to the border.
    pub(crate) fn region(&self, artwork: &Region2) -> Region2 {
        let shape = self.fit.shape(artwork);
        match self.step {
            Step::Pocket | Step::Ridge => shape,
            Step::Plug => {
                let out = self.border + self.walls().foot();
                shape.offset(out).subtract(&shape)
            }
        }
    }

    /// Whether the way round the floor of `region` from `at` on is along the
    /// border and not along the wall of the plug.
    pub(crate) fn is_border(&self, artwork: &Region2, at: Point2) -> bool {
        let wall = self.walls().on_floor();
        let border = self.border - self.fit.tip;
        self.step == Step::Plug
            && self.fit.shape(artwork).boundary_distance(at) > 0.5 * (wall + border)
    }
}

/// The region between the closed curves of `geometry` that a V-carving with
/// these `params` picks. `None` when there is none, or a curve is an error,
/// which the calculation gives.
pub fn artwork_region(geometry: &SetupGeometry, params: &Params, tol: f64) -> Option<Region2> {
    let Some(PValue::Selection(picks)) = params.get("geometry.drive_curves") else {
        return None;
    };
    let pieces = curve_pieces(geometry, picks, tol / 4.0, "geometry.drive_curves").ok()?;
    let chains = chain_pieces(pieces, geometry.tol_model().max(1e-5));
    let closed: Vec<_> = chains.into_iter().filter(|c| c.path.closed).collect();
    let chains = distinct(closed, 0.5 * tol, Use::Nest).chains;
    let region = nest(chains.iter().map(Chain::ccw_loop).collect());
    (!region.is_empty()).then_some(region)
}

/// What an artwork is too narrow for.
#[derive(Clone, Default, Debug)]
pub struct Narrow {
    /// Places that the pocket does not have: no wider than the tip.
    pub lost: Vec<Point2>,
    /// Shapes whose pocket ends in a V and has no floor.
    pub shallow: Vec<Point2>,
    /// Places where two shapes are one in both halves: they are closer
    /// together than the tip is wide.
    pub joined: Vec<Point2>,
    /// Shapes whose plug ends in a ridge and has no flat face.
    pub sharp: Vec<Point2>,
    /// How many shapes there are.
    pub shapes: usize,
}

/// Looks for places of the `artwork` that are too narrow for `fit`.
pub fn narrow(fit: &Fit, artwork: &Region2, tol: f64) -> Narrow {
    let shape = fit.shape(artwork);
    let whole = areas(&shape);
    // A corner always loses a little to a flat tip, and so does the end of a
    // strip. What is longer than the tip is wide is a detail.
    let long = 2.0 * fit.tip + tol;
    let far = |part: &Region2, from: &Region2| -> Option<Point2> {
        let at = |s: Seg2| [s.a, s.point_at(0.5)];
        let far = |p: Point2| match from.contains(p) {
            Inside::Out if from.is_empty() => f64::INFINITY,
            Inside::Out => from.boundary_distance(p),
            _ => 0.0,
        };
        (part.segs().flat_map(at))
            .map(|p| (far(p), p))
            .filter(|f| f.0 > long)
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|f| f.1)
    };
    let mut out = Narrow {
        shapes: whole.len(),
        ..Narrow::default()
    };
    let hole = fit.hole_at(&shape, 0.0);
    if fit.tip > 0.0 {
        out.lost = (areas(&shape.subtract(&hole)).iter())
            .filter_map(|a| far(a, &hole))
            .collect();
        // Material between two edges that is gone: a corner loses less than
        // the square of the tip.
        out.joined = (areas(&shape.subtract(artwork)).iter())
            .filter(|a| {
                let (lo, hi) = a.bbox();
                lo.distance(hi) > 4.0 * fit.tip + tol
            })
            .map(inside)
            .collect();
    }
    out.shallow = (whole.iter())
        .filter(|a| !fit.hole_at(a, 0.0).is_empty())
        .filter(|a| fit.pocket().floor(a).is_empty())
        .map(inside)
        .collect();
    out.sharp = (whole.iter())
        .filter(|a| !fit.hole_at(a, 0.0).is_empty())
        .filter(|a| fit.plug_at(a, fit.face()).is_empty())
        .map(inside)
        .collect();
    out
}

/// What the toolpath of the V tool says about the details of `artwork`, whose
/// surface is at `top`: an error when nothing of it can be cut, and nothing
/// for the ridge pass, which has the messages of the plug before it.
pub(crate) fn messages(i: &InlayCut, artwork: &Region2, top: f64, tol: f64) -> Vec<Diagnostic> {
    if i.step == Step::Ridge {
        return Vec::new();
    }
    let fit = &i.fit;
    let mm = |v: f64| {
        let s = format!("{v:.2}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    };
    let at = |p: &[Point2]| p.iter().map(|p| [p.x(), p.y(), top]).collect::<Vec<_>>();
    let wide = 2.0 * fit.tip;
    if fit.hole_at(&fit.shape(artwork), 0.0).is_empty() {
        let d = Diagnostic::error(
            "inlay.detail.none",
            format!(
                "nothing of the artwork is wider than the tip of the V tool, {} mm: take a V \
                 tool with a smaller tip, or make the artwork larger",
                mm(wide)
            ),
        );
        return vec![d];
    }
    let n = narrow(fit, artwork, tol);
    let mut out = Vec::new();
    let mut warn = |code: &str, places: &[Point2], m: String| {
        if !places.is_empty() {
            out.push(Diagnostic::warning(code, m).with_places(at(places)));
        }
    };
    warn(
        "inlay.detail.lost",
        &n.lost,
        format!(
            "{} of the artwork no wider than the tip of the V tool, {} mm: they are cut in \
             neither half",
            count(n.lost.len(), "place is", "places are"),
            mm(wide)
        ),
    );
    warn(
        "inlay.detail.joined",
        &n.joined,
        format!(
            "{} of the artwork closer together than the tip of the V tool is wide, {} mm: they \
             are joined there in both halves",
            count(n.joined.len(), "pair of edges is", "pairs of edges are"),
            mm(wide)
        ),
    );
    let of = n.shapes;
    if i.step == Step::Pocket {
        warn(
            "inlay.detail.shallow",
            &n.shallow,
            format!(
                "{} of {of} too narrow for the depth of the pocket: they end in a V, and are \
                 less deep. A shape needs {} mm for a floor",
                count(n.shallow.len(), "shape is", "shapes are"),
                mm(2.0 * (fit.tip + fit.pocket_depth * fit.tan))
            ),
        );
    } else {
        warn(
            "inlay.detail.sharp",
            &n.sharp,
            format!(
                "{} of {of} too narrow for a flat face on the plug: they end in a ridge, and \
                 only their walls are glued. A shape needs {} mm for a face",
                count(n.sharp.len(), "shape is", "shapes are"),
                mm(2.0 * fit.face() * fit.tan)
            ),
        );
    }
    out
}

fn count(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

#[cfg(test)]
mod tests;
