// SPDX-License-Identifier: MIT OR Apache-2.0

//! `chamfer_2d` (D09 §2.7, D15b §2.5): a V tool along horizontal edges, its
//! tip below the edge and its axis offset to the side away from the
//! material, so the cone cuts a chamfer of the set width.

use super::contour_2d::{offset_chain, selection_z};
use super::depths::heights_at;
use crate::blind::{BlindFaces, QueryError};
use crate::chain::{Piece, chain_pieces};
use crate::copies::{Use, distinct};
use crate::cutter::profile::Cutter;
use crate::drive::{curve_pieces, wall_edges};
use crate::geometry::SetupGeometry;
use crate::gouge::{self, Own};
use crate::leads::Model;
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, link_over};
use crate::moves::finish;
use crate::path2::Path2;
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{GeometryGroup, Side, resolve};
use fluut_path::ToolpathResult;

#[derive(Debug)]
pub struct Chamfer2d;

/// Spacing of the tip-gouge probes along a pass, mm.
const PROBE_STEP: f64 = 1.0;

/// The picked curves and the edges of the picked faces, as they are before they are joined.
pub(crate) fn drive_pieces(
    g: &SetupGeometry,
    geo: &GeometryGroup,
    tol: f64,
) -> Result<Vec<Piece>, Diagnostic> {
    let mut pieces = curve_pieces(g, &geo.drive_curves, tol / 4.0, "geometry.drive_curves")?;
    pieces.extend(wall_edges(
        g,
        &geo.drive_faces,
        &geo.excluded_faces,
        tol / 4.0,
        true,
    )?);
    Ok(pieces)
}

impl ToolpathType for Chamfer2d {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Chamfer2d
    }

    fn role(&self) -> Role {
        Role::Finish
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
        let r0 = resolve(&tp.params, input.tool, input.material);
        let tol = r0.passes.machining_tolerance.max(1e-4);
        let g = input.geometry;
        let pieces = drive_pieces(g, &r0.geometry, tol).map_err(|d| fail(vec![d]))?;
        let chains = chain_pieces(pieces, g.tol_model().max(1e-5));
        let chains = distinct(chains, 0.5 * tol, Use::Follow).chains;
        let prep = prepare(input, selection_z(&chains)).map_err(|e| match e {
            CamError::Invalid(d) => fail(d),
            e => e,
        })?;
        let mut diags = prep.warnings;
        let p = &prep.params;
        let Some(c) = p.chamfer().cloned() else {
            return Err(CamError::Unavailable("not a chamfer_2d toolpath".into()));
        };
        let (Some(alpha), rt) = (input.tool.v_angle(), input.tool.tip_radius()) else {
            return Err(CamError::Unavailable("chamfer_2d needs a V tool".into()));
        };
        let (d, o) = c.depth_and_offset(alpha, rt);
        let mut errors = Vec::new();
        if chains.is_empty() {
            errors.push(Diagnostic::error(
                "cam.geometry.drive.empty",
                "the drive selection gives no edges to chamfer",
            ));
        }
        for ch in &chains {
            if ch.z.hi - ch.z.lo > tol {
                errors.push(Diagnostic::error(
                    "cam.chamfer_2d.edge.not_horizontal",
                    format!(
                        "a drive chain is not at one Z (it spans {} to {})",
                        ch.z.lo, ch.z.hi
                    ),
                ));
            }
            let side = side_of(c.side, ch.path.closed);
            let wrong = if ch.path.closed {
                matches!(side, Side::Left | Side::Right)
            } else {
                matches!(side, Side::Inside | Side::Outside)
            };
            if wrong {
                errors.push(
                    Diagnostic::error(
                        "param.chamfer_2d.side.closure",
                        "inside and outside need closed chains; left and right need open ones",
                    )
                    .at("passes.side"),
                );
            }
        }
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        // Each edge has its own top height, and its chamfer hangs on that.
        let mut paths = Vec::new();
        for ch in &chains {
            let top = heights_at(input, p, ch.z).map_err(|d| fail(vec![d]))?.top;
            let side = side_of(c.side, ch.path.closed);
            paths.extend(
                offset_chain(ch, side, o, c.direction)
                    .into_iter()
                    .map(|(p, turn)| (p, turn, top)),
            );
        }
        let highest = paths.iter().map(|p| p.2).fold(prep.heights.top, f64::max);
        if tip_gouges(input, &paths, d, rt, tol)? {
            diags.push(Diagnostic::error(
                "cam.chamfer_2d.tip_gouge",
                format!("the tool tip at {d} mm below the edge would touch the model below it"),
            ));
            return Err(fail(diags));
        }
        let mut cuts = Vec::new();
        let near = input.near();
        let mut prev_end = None;
        // Steps: the paths, the linking, then the check of the cuts.
        let steps = input.steps(paths.len() as u64 + 1 + gouge::STEPS);
        for (path, turn, top) in paths {
            steps.tick();
            let mut path = path;
            if path.closed
                && let Some(q) = prev_end
            {
                path = path.rotated(near(&path, q).0, 1e-9);
            }
            prev_end = Some(path.end());
            // As far from every edge as the pass, a lead cuts none of them
            // deeper than the chamfer.
            cuts.push(Cut {
                lead_room: if o > 0.0 {
                    LeadRoom::Off(o)
                } else {
                    LeadRoom::Free
                },
                ..Cut::flat(path, top - d, turn, top)
            });
        }
        let curves: Vec<_> = chains.iter().map(|ch| ch.path.clone()).collect();
        let model = Model::of(input, &p.linking, 0.0, tol)?;
        let cx = LinkCx {
            heights: prep.heights,
            material_top: input.env.stock_top.max(highest),
            linking: &p.linking,
            tool_diameter: input.tool.diameter,
            tol,
            safe: &[],
            curves: &curves,
            model: model.as_ref(),
            offset_by: None,
            monitor: input.monitor,
        };
        let passes = link_over(&cuts, &cx, StockFloor::of(input), &mut diags);
        steps.tick();
        let passes = finish(
            passes,
            p.passes.output_arcs,
            p.passes.max_segment_length,
            tol,
        );
        let own = Own {
            edge: c.chamfer_width,
            ..Own::default()
        };
        gouge::warn(input, &passes, own, tol, &steps, &mut diags);
        let result = ToolpathResult::new(passes).map_err(CamError::Path)?;
        Ok(Generated {
            result,
            diagnostics: tag(diags, tp),
        })
    }
}

fn side_of(side: Option<Side>, closed: bool) -> Side {
    side.unwrap_or(if closed { Side::Outside } else { Side::Right })
}

/// Whether a flat disc of the tip radius (a little smaller, so a tip just
/// touching a wall does not count) `d` below the top height of each of `paths`
/// meets the model: the drop of that disc stops above there (D15b §2.5).
fn tip_gouges(
    input: &StrategyInput,
    paths: &[(Path2, crate::link::Turn, f64)],
    d: f64,
    rt: f64,
    tol: f64,
) -> Result<bool, BlindFaces> {
    let r = (rt - tol).max(0.5 * rt).max(1e-3);
    let Some(cutter) = Cutter::flat(2.0 * r) else {
        return Ok(false);
    };
    if let Some(b) = BlindFaces::lost(input.geometry) {
        return Err(b);
    }
    let q = match SurfaceQuery::new(input.geometry, &FaceSets::default(), cutter, 0.0) {
        Ok(q) => q,
        Err(QueryError::Cutter) => return Ok(false),
        Err(QueryError::Blind(b)) => return Err(b),
    };
    for (path, _, top) in paths {
        let z = top - d;
        input.check();
        let len = path.length();
        let n = (len / PROBE_STEP).ceil().max(1.0) as usize;
        for k in 0..=n {
            if k % 64 == 0 {
                input.check();
            }
            let pt = path.at(len * k as f64 / n as f64).0;
            if q.drop(pt.x(), pt.y()).is_some_and(|hit| hit.tip > z + tol) {
                return Ok(true);
            }
        }
    }
    Ok(false)
}
