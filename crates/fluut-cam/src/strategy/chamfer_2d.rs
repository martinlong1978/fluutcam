// SPDX-License-Identifier: MIT OR Apache-2.0

//! `chamfer_2d` (D09 §2.7, D15b §2.5): a V tool along horizontal edges, its
//! tip below the edge and its axis offset to the side away from the
//! material, so the cone cuts a chamfer of the set width. On which side of an
//! edge the material is, the part says ([`super::part_side`]).

use super::contour_2d::{offset_chain, selection_z};
use super::depths::heights_at;
use super::part_side::{AskPart, Unclear};
use super::places;
use super::profiles::Nesting;
use crate::blind::{BlindFaces, QueryError};
use crate::chain::{Chain, Piece, chain_pieces, crossing};
use crate::copies::{Use, distinct};
use crate::cutter::profile::Cutter;
use crate::drive::{curve_pieces, wall_edges};
use crate::geometry::SetupGeometry;
use crate::gouge::{self, Own};
use crate::leads::Model;
use crate::link::{Cut, LeadRoom, LinkCx, StockFloor, Turn, link_over, tool_normal};
use crate::monitor::Steps;
use crate::moves::finish;
use crate::path2::Path2;
use crate::surface::{FaceSets, SurfaceQuery};
use crate::toolpath::{CamError, Generated, Role, StrategyInput, ToolpathType, prepare, tag};
use fluut_geom::{Point2, Point3, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{GeometryGroup, Side, resolve};
use fluut_path::ToolpathResult;
use rayon::prelude::*;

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
        let sides = if errors.is_empty() {
            sides(input, &chains, c.side, tol, &mut errors)?
        } else {
            Vec::new()
        };
        if !errors.is_empty() {
            diags.extend(errors);
            return Err(fail(diags));
        }
        // Each edge has its own top height, and its chamfer hangs on that.
        let mut paths = Vec::new();
        let (mut small, mut before) = (Vec::new(), Vec::new());
        for (i, (ch, side)) in chains.iter().zip(sides).enumerate() {
            let top = heights_at(input, p, ch.z).map_err(|d| fail(vec![d]))?.top;
            let found = offset_chain(ch, side, o, c.direction);
            if found.is_empty() {
                small.push((i, ch.stop()));
            }
            let pass = |(path, turn)| Pass {
                path,
                turn,
                top,
                chain: i,
            };
            paths.extend(found.into_iter().map(pass));
            if c.side.is_none() && side == Side::Inside {
                let old = offset_chain(ch, Side::Outside, o, c.direction);
                before.push((i, ch.stop(), old.into_iter().map(pass).collect::<Vec<_>>()));
            }
        }
        if !small.is_empty() {
            diags.push(Diagnostic::warning(
                "cam.chamfer_2d.offset_empty",
                format!(
                    "there is no chamfer on {}: the tool has no room inside, {o} mm off the edge",
                    named(&small, &chains)
                ),
            ));
        }
        // Steps: the cone beside each path, the paths, the linking, then the
        // check of the cuts.
        let steps = input.steps(2 * paths.len() as u64 + 1 + gouge::STEPS);
        let query = tip_query(input, rt, tol)?;
        // `outside` was the default of every loop. Where that went through, the
        // tool now goes on the other side without a word from the user.
        let changed: Vec<(usize, Point3)> = (before.iter())
            .filter(|(_, _, old)| {
                let hit = |q| !tip_gouges(input, q, old, d, tol).is_empty();
                !old.is_empty() && !query.as_ref().is_some_and(hit)
            })
            .map(|b| (b.0, b.1))
            .collect();
        if !changed.is_empty() {
            diags.push(
                Diagnostic::warning(
                    "cam.chamfer_2d.side.inside",
                    format!(
                        "no side is set, and the tool goes inside {}. Up to version \
                         0.2.0-beta.7 it went outside. Set the side to `auto` if inside is right",
                        named(&changed, &chains)
                    ),
                )
                .at("passes.side"),
            );
        }
        let highest = paths.iter().map(|p| p.top).fold(prep.heights.top, f64::max);
        let touched = match &query {
            Some(q) => tip_gouges(input, q, &paths, d, tol),
            None => Vec::new(),
        };
        if !touched.is_empty() {
            diags.push(Diagnostic::error(
                "cam.chamfer_2d.tip_gouge",
                format!(
                    "the tool tip at {d} mm below the edge would touch the model below it, on {}",
                    named(&touched, &chains)
                ),
            ));
            return Err(fail(diags));
        }
        let cone = Cone {
            tip: rt,
            tan: libm::tan(alpha),
            radius: input.tool.radius(),
            depth: d,
            off: o,
            width: c.chamfer_width,
        };
        let cut = match &query {
            Some(q) => part_cuts(input, q, &paths, &chains, &cone, tol, &steps),
            None => {
                paths.iter().for_each(|_| steps.tick());
                Vec::new()
            }
        };
        if !cut.is_empty() {
            let message = format!(
                "the side of the tool would cut into the part beside or above the edge, on {}",
                named(&cut, &chains)
            );
            let code = "cam.chamfer_2d.part_cut";
            // Who sets a side by hand may want that, and so may who had the
            // `right` of an open chain: it is said, and was not before.
            let asked =
                (cut.iter()).any(|a| side_of(c.side, chains[a.0].path.closed) == Side::Auto);
            if asked {
                diags.push(Diagnostic::error(code, message));
                return Err(fail(diags));
            }
            diags.push(Diagnostic::warning(code, message));
        }
        let mut cuts = Vec::new();
        let near = input.near();
        let mut prev_end = None;
        for Pass {
            mut path,
            turn,
            top,
            ..
        } in paths
        {
            steps.tick();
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
    side.unwrap_or(if closed { Side::Auto } else { Side::Right })
}

/// A path of the tool, for the edges of a chain.
struct Pass {
    path: Path2,
    turn: Turn,
    /// The height of the edges.
    top: f64,
    chain: usize,
}

/// The side of each chain. For `auto` the part is asked (D20 §6), and a chain
/// without an answer is an error. Without a part, as on a Sheet, the closed
/// curves count as in `contour_2d`: one that an even number of others holds is
/// an outline.
fn sides(
    input: &StrategyInput,
    chains: &[Chain],
    set: Option<Side>,
    tol: f64,
    errors: &mut Vec<Diagnostic>,
) -> Result<Vec<Side>, CamError> {
    let mut sides: Vec<Side> = chains.iter().map(|c| side_of(set, c.path.closed)).collect();
    if !sides.contains(&Side::Auto) {
        return Ok(sides);
    }
    // A face that could not be read may be the wall beside an edge.
    if let Some(b) = BlindFaces::lost(input.geometry) {
        return Err(b.into());
    }
    let Some(mut part) = AskPart::new(input.geometry, tol, input.monitor) else {
        if chains
            .iter()
            .zip(&sides)
            .any(|(c, s)| *s == Side::Auto && !c.path.closed)
        {
            errors.push(
                Diagnostic::error(
                    "param.chamfer_2d.side.closure",
                    "there is no part here, and without one the side `auto` needs closed curves: \
                     for an open one set `left` or `right`",
                )
                .at("passes.side"),
            );
        } else {
            // Which side is the part is not known where two curves cross.
            errors.extend(crossing(chains, tol));
        }
        let depth = Nesting::of(chains).depth;
        for (side, depth) in sides.iter_mut().zip(depth) {
            if *side == Side::Auto {
                *side = if depth.is_multiple_of(2) {
                    Side::Outside
                } else {
                    Side::Inside
                };
            }
        }
        return Ok(sides);
    };
    // The chains without an answer, by the reason.
    let mut unclear: Vec<(Unclear, Vec<(usize, Point3)>)> = Vec::new();
    for (i, (chain, side)) in chains.iter().zip(&mut sides).enumerate() {
        if *side != Side::Auto {
            continue;
        }
        input.check();
        match part.of(chain) {
            Ok(at) => *side = at.away(&chain.path),
            Err((why, at)) => match unclear.iter_mut().find(|u| u.0 == why) {
                Some(u) => u.1.push((i, at)),
                None => unclear.push((why, vec![(i, at)])),
            },
        }
    }
    for (why, at) in unclear {
        let why = match why {
            Unclear::Both => {
                "just below the edge the part is on both sides. It may be the foot of a wall, or \
                 the edge of a fillet"
                    .into()
            }
            Unclear::Neither => "just below the edge the part is on neither side".into(),
            Unclear::Changes => "the part changes from one side of the edge to the other".into(),
            Unclear::Small => "it is too small".into(),
            Unclear::NoSection(e) => format!("the part cannot be looked at ({e})"),
        };
        errors.push(
            Diagnostic::error(
                "cam.chamfer_2d.side.unclear",
                format!(
                    "it is not clear on which side the tool goes on {}: {why}. Take it off the \
                     picks, or set the side",
                    named(&at, chains)
                ),
            )
            .at("passes.side"),
        );
    }
    Ok(sides)
}

/// The chains of a message, by their numbers in the order of the picks, and a
/// place on each.
fn named(at: &[(usize, Point3)], chains: &[Chain]) -> String {
    const MOST: usize = 3;
    let (one, many) = if chains.iter().all(|c| c.path.closed) {
        ("loop", "loops")
    } else {
        ("chain", "chains")
    };
    let places = places(&at.iter().map(|a| a.1).collect::<Vec<_>>());
    let of = chains.len();
    let numbers: Vec<String> = (at.iter().take(MOST))
        .map(|a| (a.0 + 1).to_string())
        .collect();
    match numbers.as_slice() {
        [_] if of == 1 => format!("the {one} at {places}"),
        [n] => format!("{one} {n} of {of} at {places}"),
        _ => format!("{many} {} of {of} at {places}", numbers.join(", ")),
    }
}

/// The model against a flat disc of the tip radius, a little smaller, so a tip
/// just touching a wall does not count. `None` where there is none to ask.
fn tip_query<'a>(
    input: &StrategyInput<'a>,
    rt: f64,
    tol: f64,
) -> Result<Option<SurfaceQuery<'a>>, BlindFaces> {
    let r = (rt - tol).max(0.5 * rt).max(1e-3);
    let Some(cutter) = Cutter::flat(2.0 * r) else {
        return Ok(None);
    };
    if let Some(b) = BlindFaces::lost(input.geometry) {
        return Err(b);
    }
    match SurfaceQuery::new(input.geometry, &FaceSets::default(), cutter, 0.0) {
        Ok(q) => Ok(Some(q)),
        Err(QueryError::Cutter) => Ok(None),
        Err(QueryError::Blind(b)) => Err(b),
    }
}

/// Where the tip disc of `q`, `d` below the top height of each of `paths`,
/// first meets the model, for each chain where it does: the drop of that disc
/// stops above there (D15b §2.5).
fn tip_gouges(
    input: &StrategyInput,
    q: &SurfaceQuery,
    paths: &[Pass],
    d: f64,
    tol: f64,
) -> Vec<(usize, Point3)> {
    let mut found: Vec<(usize, Point3)> = Vec::new();
    for p in paths {
        if found.last().is_some_and(|f| f.0 == p.chain) {
            continue;
        }
        let z = p.top - d;
        input.check();
        let len = p.path.length();
        let n = (len / PROBE_STEP).ceil().max(1.0) as usize;
        for k in 0..=n {
            if k % 64 == 0 {
                input.check();
            }
            let pt = p.path.at(len * k as f64 / n as f64).0;
            if q.drop(pt.x(), pt.y()).is_some_and(|hit| hit.tip > z + tol) {
                found.push((p.chain, Point3::new(pt.x(), pt.y(), z)));
                break;
            }
        }
    }
    found
}

/// The tool at its depth beside an edge.
struct Cone {
    /// The radius of the tip, the tangent of the half angle, and the radius.
    tip: f64,
    tan: f64,
    radius: f64,
    /// The tip below the edge, and the axis off it.
    depth: f64,
    off: f64,
    width: f64,
}

/// Spacing along a path of the places where the cone is held against the
/// part, and of the probes across it, mm. A corner that points at the edge can
/// be missed by half of it.
const ALONG: f64 = 0.1;
const ACROSS: f64 = 0.05;
/// The part is cut into from this depth on, mm.
const INTO: f64 = 0.05;

/// Where the side of the tool first cuts into the part, for each chain where
/// it does: into what is higher than the edge, and into what starts beside the
/// edge within its reach, such as a step or a neighbour. Its own chamfers, of
/// every picked edge, are none of it, nor is the foot of a wall that leans out
/// from the edge. [`gouge::warn`] does not see these cuts while they are no
/// wider than the chamfer.
fn part_cuts(
    input: &StrategyInput,
    q: &SurfaceQuery,
    paths: &[Pass],
    chains: &[Chain],
    cone: &Cone,
    tol: f64,
    steps: &Steps,
) -> Vec<(usize, Point3)> {
    let Some(needle) = Cutter::flat(2e-3) else {
        return Vec::new();
    };
    let into = INTO.max(1.5 * tol);
    // The tool above the height of the edge. Between two heights it is in the
    // part only where a disc as wide as at the upper one, and as low as the
    // lower one, is; so where that is clear nothing of it is looked at again.
    let at_edge = cone.off + cone.width;
    let high = ((cone.radius - at_edge) / cone.tan).max(0.0);
    let wide = |h: f64| Cutter::flat(2.0 * (at_edge + h * cone.tan - tol).min(cone.radius));
    let above = |x: f64, y: f64, top: f64| {
        let meets = |r: f64, h: f64| wide(r).is_some_and(|c| q.any_above(&c, x, y, top + h + into));
        let mut open = vec![(0.0, high)];
        if !meets(high, 0.0) {
            return false;
        }
        while let Some((lo, hi)) = open.pop() {
            if !meets(hi, lo) {
                continue;
            }
            if hi - lo < 0.5 * into {
                return true;
            }
            let mid = 0.5 * (lo + hi);
            open.extend([(mid, hi), (lo, mid)]);
        }
        // The widest part, all the way up.
        meets(high, high)
    };
    // At the height of the edge the cone is this wide, from its axis.
    let across = ((cone.off + at_edge) / ACROSS).ceil() as usize;
    // All that the probes across can meet, in one disc beside the edge: where
    // that is clear, as beside an upright wall, they are not needed.
    let room = Cutter::flat(cone.off + at_edge - ACROSS);
    // Whether the cone is at `z` over a place no deeper than the chamfer of
    // another picked edge takes it.
    let own = |p: Point2, z: f64| {
        chains.iter().any(|c| {
            let off = c.path.closest(p).1;
            off <= cone.width && z >= c.z.hi - (cone.width - off) / cone.tan - into
        })
    };
    let beside = |p: Point2, out: Vec2, top: f64| {
        let low = top - cone.depth;
        let edge = p + out * -cone.off;
        let mid = edge + out * (0.5 * (cone.off + at_edge + ACROSS));
        if (room.as_ref()).is_some_and(|c| !q.any_above(c, mid.x(), mid.y(), low + into)) {
            return None;
        }
        // The steepest way down from the edge to what is beside it so far.
        let mut steep = 0.0f64;
        (1..=across).find_map(|k| {
            let s = k as f64 * ACROSS;
            let at = edge + out * s;
            let z = q
                .top_with(&needle, at.x(), at.y(), low)
                .map_or(low, |z| z.max(low));
            let down = (top - z) / s;
            // The cone between this probe and the one before.
            let from = (s - 0.5 * ACROSS - cone.off).abs() - cone.tip;
            let cut = low + from.max(0.0) / cone.tan;
            let steps_out = down < 0.9 * steep && z > cut + into && !own(at, cut);
            // The edge of the path may be off the true one by the tolerance.
            steep = steep.max((top - z) / (s + tol));
            steps_out.then(|| Point3::new(at.x(), at.y(), z))
        })
    };
    let mut found: Vec<(usize, Point3)> = Vec::new();
    for p in paths {
        steps.tick();
        if found.last().is_some_and(|f| f.0 == p.chain) {
            continue;
        }
        let len = p.path.length();
        let n = (len / ALONG).ceil().max(1.0) as usize;
        let hit = (0..=n).into_par_iter().find_map_first(|k| {
            if k % 16 == 0 {
                input.check();
            }
            let (pt, dir) = p.path.at(len * k as f64 / n as f64);
            if above(pt.x(), pt.y(), p.top) {
                return Some(Point3::new(pt.x(), pt.y(), p.top));
            }
            beside(pt, tool_normal(dir, p.turn), p.top)
        });
        found.extend(hit.map(|at| (p.chain, at)));
    }
    found
}
