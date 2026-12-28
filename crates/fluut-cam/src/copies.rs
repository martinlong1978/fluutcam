// SPDX-License-Identifier: MIT OR Apache-2.0

//! Curves that are picked twice in the same place (#207). Drawings often have
//! an outline twice, one exactly over the other. Counted twice it would turn
//! the islands in it into a part of the pocket, so it counts once.

use crate::chain::{Chain, chain_pieces};
use crate::drive::curve_pieces;
use crate::path2::seg_closest;
use crate::region::Seg2;
use crate::strategy::places;
use crate::strategy::{chamfer_2d, contour_2d, vcarve};
use crate::toolpath::StrategyInput;
use fluut_geom::{Interval, Point2, Point3};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::resolve;

/// Two closed curves no farther apart than this all along, mm, are most
/// likely meant to be one.
pub(crate) const NEAR: f64 = 0.1;

/// Distance of the places at which a segment is compared, mm.
const STEP: f64 = 0.5;

/// What a toolpath does with its chains.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Use {
    /// The closed ones bound a region: one inside another is an island.
    Nest,
    /// The tool goes along each.
    Follow,
}

/// Chains with nothing twice.
#[derive(Debug)]
pub struct Distinct {
    pub chains: Vec<Chain>,
    /// Where each copy that was left out starts.
    pub copies: Vec<Point3>,
    /// Where each closed chain starts that is nearly the same as one before
    /// it. Only for [`Use::Nest`].
    pub near: Vec<Point3>,
}

/// Leaves out the chains that run within `tol` of another one all along,
/// whichever way they run and wherever they start. The first of them stays.
///
/// For [`Use::Nest`] these are the closed chains that are the same seen from
/// above; the one that stays gets the Z range of all. For [`Use::Follow`] the
/// heights must be the same too, and an open chain is also left out when it
/// is a part of another chain.
pub fn distinct(chains: Vec<Chain>, tol: f64, how: Use) -> Distinct {
    let boxes: Vec<Box2> = chains.iter().map(|c| Box2::of(&c.path.segs)).collect();
    let covers = |a: usize, b: usize, tol: f64| {
        boxes[a].has(chains[b].path.start(), tol)
            && covers(&chains[a].path.segs, &chains[b].path.segs, tol)
    };
    let same = |a: usize, b: usize, tol: f64| covers(a, b, tol) && covers(b, a, tol);
    let mut z: Vec<Interval> = chains.iter().map(|c| c.z).collect();
    let mut out = vec![false; chains.len()];
    let (mut copies, mut near) = (Vec::new(), Vec::new());
    let start = |c: &Chain| {
        let p = c.path.start();
        Point3::new(p.x(), p.y(), c.z.hi)
    };
    for i in 0..chains.len() {
        let closed = chains[i].path.closed;
        let of = match how {
            Use::Nest => {
                (0..i).find(|&j| closed && !out[j] && chains[j].path.closed && same(j, i, tol))
            }
            Use::Follow => {
                let level = |j: usize| {
                    let (a, b) = (chains[j].z, chains[i].z);
                    a.lo <= b.lo + tol && b.hi <= a.hi + tol
                };
                (0..chains.len()).find(|&j| {
                    j != i
                        && !out[j]
                        && level(j)
                        && if closed {
                            j < i
                                && chains[j].path.closed
                                && (chains[j].z.lo - chains[i].z.lo).abs() <= tol
                                && (chains[j].z.hi - chains[i].z.hi).abs() <= tol
                                && same(j, i, tol)
                        } else {
                            covers(j, i, tol) && (j < i || !covers(i, j, tol))
                        }
                })
            }
        };
        if let Some(j) = of {
            out[i] = true;
            copies.push(start(&chains[i]));
            if how == Use::Nest {
                z[j] = Interval {
                    lo: z[j].lo.min(z[i].lo),
                    hi: z[j].hi.max(z[i].hi),
                };
            }
        } else if how == Use::Nest
            && closed
            && (0..i).any(|j| !out[j] && chains[j].path.closed && same(j, i, NEAR))
        {
            near.push(start(&chains[i]));
        }
    }
    let chains = (chains.into_iter().zip(z).zip(out))
        .filter(|(_, out)| !out)
        .map(|((c, z), _)| Chain { z, ..c })
        .collect();
    Distinct {
        chains,
        copies,
        near,
    }
}

/// The warnings of a toolpath about picked curves that are there twice. The
/// types leave the copies out themselves, with [`distinct`]; closed curves
/// that are only nearly the same stop them ([`crate::chain::crossing`]).
pub(crate) fn warnings(input: &StrategyInput) -> Vec<Diagnostic> {
    use ToolpathTypeId as T;
    let kind = input.toolpath.kind();
    let p = resolve(&input.toolpath.params, input.tool, input.material);
    let tol = p.passes.machining_tolerance.max(1e-4);
    let g = input.geometry;
    let field = "geometry.drive_curves";
    let drive = match kind {
        T::Pocket2d | T::OptimisedLoad2d => {
            curve_pieces(g, &p.geometry.drive_curves, tol / 4.0, field).map(|v| (v, Use::Nest))
        }
        T::Trace | T::Engrave => {
            curve_pieces(g, &p.geometry.drive_curves, tol / 4.0, field).map(|v| (v, Use::Follow))
        }
        T::Contour2d => contour_2d::drive_pieces(g, &p.geometry, tol).map(|v| (v, Use::Follow)),
        T::Chamfer2d => chamfer_2d::drive_pieces(g, &p.geometry, tol).map(|v| (v, Use::Follow)),
        _ => Ok((Vec::new(), Use::Follow)),
    };
    let field_b = "geometry.boundary.curves";
    let boundary = (p.geometry.boundary.as_ref())
        .map(|b| curve_pieces(g, &b.curves, tol / 4.0, field_b).map(|v| (v, Use::Nest)));
    let border = (p.geometry.border.as_ref())
        .map(|b| curve_pieces(g, &b.curves, tol / 4.0, vcarve::BORDER).map(|v| (v, Use::Nest)));
    let mut picked = Vec::new();
    // A pick that cannot be read is an error of the type itself.
    for (r, field) in [
        (Some(drive), field),
        (boundary, field_b),
        (border, vcarve::BORDER),
    ] {
        let Some(Ok((pieces, how))) = r else { continue };
        let chains = chain_pieces(pieces, g.tol_model().max(1e-5));
        match p.engrave() {
            Some(e) if how == Use::Follow => {
                let (shapes, lines) = vcarve::sorted(chains, e.lines);
                picked.extend([(shapes, Use::Nest, field), (lines, Use::Follow, field)]);
            }
            _ => picked.push((chains, how, field)),
        }
    }
    let mut out = Vec::new();
    for (chains, how, field) in picked {
        let d = distinct(chains, 0.5 * tol, how);
        if let Some(first) = d.copies.first() {
            let (n, are) = match d.copies.len() {
                1 => ("1 copy".to_string(), "is"),
                n => (format!("{n} copies"), "are"),
            };
            out.push(
                Diagnostic::warning(
                    "cam.geometry.chains_double",
                    format!(
                        "a curve is picked more than once in the same place: {n} {are} left out, \
                         the first at {}",
                        places(&[*first])
                    ),
                )
                .at(field),
            );
        }
    }
    out
}

/// Whether `a` and `b` run within `tol` of each other all along.
pub(crate) fn same_way(a: &[Seg2], b: &[Seg2], tol: f64) -> bool {
    covers(a, b, tol) && covers(b, a, tol)
}

/// Whether all of `b` is within `tol` of `a`.
fn covers(a: &[Seg2], b: &[Seg2], tol: f64) -> bool {
    // A copy goes along `a`, so the next place is on the same segment as the
    // last one or on one beside it.
    let n = a.len();
    let mut last = 0;
    let mut on = |p: Point2| {
        let near = |k: usize| a[k].point_at(seg_closest(&a[k], p)).distance(p) <= tol;
        let hit = (0..=n / 2)
            .flat_map(|d| [(last + d) % n, (last + n - d) % n])
            .find(|&k| near(k));
        last = hit.unwrap_or(last);
        hit.is_some()
    };
    b.iter().all(|s| {
        let m = (s.length() / STEP).ceil().clamp(4.0, 64.0) as usize;
        (0..=m).all(|k| {
            on(match k {
                0 => s.a,
                k if k == m => s.b,
                k => s.point_at(k as f64 / m as f64),
            })
        })
    })
}

/// A box that holds a path.
struct Box2 {
    lo: [f64; 2],
    hi: [f64; 2],
}

impl Box2 {
    fn of(segs: &[Seg2]) -> Box2 {
        let mut b = Box2 {
            lo: [f64::INFINITY; 2],
            hi: [f64::NEG_INFINITY; 2],
        };
        for s in segs {
            // An arc of half a turn or less stands off its chord by this.
            let off = 0.5 * s.bulge.abs() * s.a.distance(s.b) * s.bulge.abs().max(1.0);
            for p in [s.a, s.b] {
                for (k, v) in [p.x(), p.y()].into_iter().enumerate() {
                    b.lo[k] = b.lo[k].min(v - off);
                    b.hi[k] = b.hi[k].max(v + off);
                }
            }
        }
        b
    }

    fn has(&self, p: Point2, tol: f64) -> bool {
        let p = [p.x(), p.y()];
        (0..2).all(|k| p[k] >= self.lo[k] - tol && p[k] <= self.hi[k] + tol)
    }
}
