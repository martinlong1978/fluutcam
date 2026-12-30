// SPDX-License-Identifier: MIT OR Apache-2.0

//! `pocket_2d` (D09 §2.2, D15 §4): clears closed regions in Z steps with
//! offset rings or a zig-zag raster and a final contour.

mod order;

use super::boundary::boundary_region;
use super::contour::places;
use super::contour_2d::selection_z;
use super::depths::{Depth, Level, Pocket, in_order, outer_chains, pockets, shortest, uneven};
use super::vcarve::{FlatOf, Walls, carving};
use crate::chain::{chain_pieces, crossing};
use crate::drive::{areas, curve_pieces, floor_regions};
use crate::gouge::{self, Own};
use crate::layout::{layout_even, layout_fixed};
use crate::link::{Cut, LinkCx, StockFloor, Turn, link_over};
use crate::moves::finish;
use crate::path2::Path2;
use crate::region::{Inside, Loop2, Region2, RegionFailure, Seg2, catch_quiet};
use crate::stock::{StockFrame, rest_level, rest_material};
use crate::toolpath::{
    CamError, Generated, Prepared, Role, StrategyInput, ToolpathType, prepare, tag,
};
use fluut_geom::{Point2, Point3, Vec2};
use fluut_model::Diagnostic;
use fluut_model::params::ToolpathTypeId;
use fluut_model::resolve::{
    BoundarySide, Containment, CutDirection, OffsetOrder, PassLayout, Pattern,
    Pocket2d as Pocket2dParams, WallPass, resolve,
};
use fluut_path::ToolpathResult;
pub(crate) use order::{Passes, first_least};
use rayon::prelude::*;

#[derive(Debug)]
pub struct Pocket2d;

/// The areas of one level: the passes, each with the index of its safe
/// region.
type LevelPlan = Vec<Vec<(usize, Path2)>>;

/// Safety cap on rings per level.
const MAX_RINGS: usize = 10_000;
/// How many rings are offset together.
const AT_ONCE: usize = 16;

impl ToolpathType for Pocket2d {
    fn id(&self) -> ToolpathTypeId {
        ToolpathTypeId::Pocket2d
    }

    fn role(&self) -> Role {
        Role::Rough
    }

    fn generate(&self, input: &StrategyInput) -> Result<Generated, CamError> {
        let tp = input.toolpath;
        let Shape {
            prep,
            pockets,
            boundary,
            tol,
        } = shape(input)?;
        let mut diags = prep.warnings;
        let p = &prep.params;
        let h = prep.heights;
        let Some(pk) = p.pocket().cloned() else {
            return Err(CamError::Unavailable("not a pocket_2d toolpath".into()));
        };
        diags.extend(not_cleared(
            input,
            &pockets,
            p.passes.stock_to_leave,
            h.top,
            tol,
        ));
        let r = input.tool.radius();
        let d = input.tool.diameter;
        let stl = p.passes.stock_to_leave;
        // The tool-centre region of each step of each pocket.
        let centre_of = |clear: &Region2, off: f64| {
            let centre = clear.offset(-(r + off));
            let (Some(b), Some(bp)) = (&boundary, &p.geometry.boundary) else {
                return centre;
            };
            let grow = match bp.containment {
                Containment::Inside => -r,
                Containment::Centre => 0.0,
                Containment::Outside => r,
            };
            match bp.side {
                BoundarySide::Inside => centre.intersect(&b.offset(grow)),
                BoundarySide::Outside => centre.subtract(&b.offset(-grow)),
            }
        };
        let steps_of = |off: f64| -> Vec<Vec<Region2>> {
            let one = |k: &Pocket| k.steps.iter().map(|(_, c)| centre_of(c, off)).collect();
            pockets.iter().map(one).collect()
        };
        // With an allowance the pass along the wall is apart from the others,
        // which clear a pocket that is smaller by it.
        let wa = pk.wall_allowance;
        let place = match pk.wall_pass {
            None if wa > 0.0 => Some(WallPass::Last),
            w => w,
        };
        let centres = steps_of(stl + wa);
        let walls = (wa > 0.0 && place != Some(WallPass::None)).then(|| steps_of(stl));
        if place == Some(WallPass::None) {
            diags.push(Diagnostic::warning(
                "cam.pocket_2d.wall_left",
                if wa > 0.0 {
                    format!(
                        "there is no pass along the wall: {:.3} mm stays on it",
                        stl + wa
                    )
                } else {
                    "there is no pass along the wall: the ends of the passes leave ridges on it"
                        .to_owned()
                },
            ));
        }
        for a in pockets
            .iter()
            .flat_map(|k| &k.steps)
            .flat_map(|s| areas(&s.1))
        {
            if a.offset(-(r + stl)).is_empty() {
                diags.push(Diagnostic::warning(
                    "cam.pocket_2d.region.unreachable",
                    "a region is narrower than the tool and is left uncut",
                ));
            }
        }
        let stepover = pk.stepover.unwrap_or(0.4 * d);
        let leave = p.passes.stock_to_leave_axial;
        let lays: Vec<Vec<Level>> = pockets
            .iter()
            .map(|k| k.levels(h.top, leave, pk.step_down))
            .collect();
        let climb = pk.direction == CutDirection::Climb;
        let turn = if climb { Turn::Left } else { Turn::Right };
        let own = Pocket2dParams {
            // The passes of the smaller pocket go along its own edge.
            wall_pass: place.filter(|_| wa == 0.0),
            ..pk.clone()
        };
        let near = input.near();
        // Levels share their passes, so where the tool comes from is not known.
        let area_paths = |a: &Region2| {
            let layout = p.passes.pass_layout;
            area_passes(a, &own, stepover, d, layout, tol, input.monitor).in_order(None, near)
        };
        // With rest machining each level clears only the tool-centre
        // positions within R of the stock left between it and the level
        // above (D15 §4); levels that meet the same stock share passes.
        let rest = (input.in_process).filter(|_| p.geometry.rest_previous);
        let windows = |k: &Pocket, lay: &[Level]| -> Option<Vec<Region2>> {
            let st = rest?;
            let tol = st.rest_tolerance(tol);
            let from: Vec<f64> = lay.iter().map(|l| rest_level(l.z, tol)).collect();
            Some(
                (st.windows(&from).iter().zip(lay))
                    .map(|(w, l)| {
                        let clear = &k.steps[l.step].1;
                        // What is to stay on the wall is not left over, and
                        // the allowance is for the pass along the wall.
                        let stays = stl.max(0.0) + wa;
                        if stays > 0.0 {
                            return rest_material(w, &clear.offset(-stays), tol);
                        }
                        rest_material(w, clear, tol)
                    })
                    .collect(),
            )
        };
        let mut safe: Vec<Region2> = Vec::new();
        // Per pocket and level: the passes of each area.
        let mut plans: Vec<Vec<LevelPlan>> = Vec::new();
        // Steps: the levels, the linking, then the check of the cuts.
        let steps = input.steps(lays.iter().map(Vec::len).sum::<usize>() as u64 + 1 + gouge::STEPS);
        for (ki, ((k, lay), centres)) in pockets.iter().zip(&lays).zip(&centres).enumerate() {
            let windows = windows(k, lay);
            let mut own: Vec<LevelPlan> = Vec::new();
            let mut seen: Vec<(usize, Option<Region2>, LevelPlan)> = Vec::new();
            for (li, l) in lay.iter().enumerate() {
                steps.tick();
                let w = windows.as_ref().map(|w| w[li].clone());
                if let Some((.., plan)) = seen.iter().find(|(s, k, _)| *s == l.step && *k == w) {
                    own.push(plan.clone());
                    continue;
                }
                let centre = &centres[l.step];
                let parts = match &w {
                    None => areas(centre),
                    Some(w) => areas(&centre.intersect(&w.offset(r)))
                        .into_iter()
                        .filter(|a| a.area() > tol * tol)
                        .collect(),
                };
                let clear = |a: Region2, safe: &mut Vec<Region2>| -> Vec<(usize, Path2)> {
                    let paths = area_paths(&a);
                    safe.push(a);
                    paths.into_iter().map(|p| (safe.len() - 1, p)).collect()
                };
                let mut plan: LevelPlan = Vec::new();
                let mut left = parts;
                // With an allowance an area is all that lies within one wall.
                // Each level has its pass along the wall, so that it never
                // meets more than a step down, also where the others do not
                // fit.
                let walls = walls.iter().flat_map(|w| areas(&w[ki][l.step]));
                for wall in walls {
                    let (here, others) = left.into_iter().partition(|a| lies_in(a, &wall));
                    left = others;
                    let here: Vec<Region2> = here;
                    let inner = here.into_iter().flat_map(|a| clear(a, &mut safe));
                    let inner: Vec<_> = inner.collect();
                    let round: Vec<Path2> = (wall.loops.iter().map(Path2::from_loop))
                        .map(|p| if climb { p } else { p.reversed() })
                        .collect();
                    safe.push(wall);
                    let si = safe.len() - 1;
                    let round = round.into_iter().map(|p| (si, p));
                    plan.push(if place == Some(WallPass::First) {
                        round.chain(inner).collect()
                    } else {
                        inner.into_iter().chain(round).collect()
                    });
                }
                plan.extend(left.into_iter().map(|a| clear(a, &mut safe)));
                seen.push((l.step, w, plan.clone()));
                own.push(plan);
            }
            plans.push(own);
        }
        let mut cuts = Vec::new();
        let mut prev_end: Option<Point2> = None;
        let mut emit = |[ki, li, ai]: [usize; 3], cuts: &mut Vec<Cut>| {
            let Level { z, from, .. } = lays[ki][li];
            for (si, path) in &plans[ki][li][ai] {
                let mut path = path.clone();
                if path.closed
                    && let Some(q) = prev_end
                {
                    path = path.rotated(near(&path, q).0, 1e-9);
                }
                prev_end = Some(path.end());
                cuts.push(Cut {
                    area: Some(*si),
                    ..Cut::flat(path, z, turn, from)
                });
            }
        };
        let counts: Vec<Vec<usize>> = plans
            .iter()
            .map(|k| k.iter().map(Vec::len).collect())
            .collect();
        let order = in_order(&lays, &counts, p.linking.order, rest.is_some());
        let order = if pk.shortest {
            let middle = |[k, l, a]: [usize; 3]| {
                let (si, _) = plans[k][l][a].first()?;
                let (lo, hi) = safe[*si].bbox();
                Some(lo + (hi - lo) * 0.5)
            };
            shortest(order, &lays, p.linking.order, input.holes_from(), middle)
        } else {
            order
        };
        for at in order {
            emit(at, &mut cuts);
        }
        let cx = LinkCx {
            heights: h,
            material_top: input.env.stock_top.max(h.top),
            linking: &p.linking,
            tool_diameter: d,
            tol,
            safe: &safe,
            curves: &[],
            model: None,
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
            into: -p.passes.stock_to_leave.min(p.passes.stock_to_leave_axial),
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

/// What a pocket clears, before any tool is chosen.
struct Shape {
    prep: Prepared,
    pockets: Vec<Pocket>,
    /// The machining boundary as it is drawn.
    boundary: Option<Region2>,
    tol: f64,
}

/// The floor of the V-carving `f` as a pocket. Its regions are the shapes at
/// the surface, and the toolpath keeps `stock_to_leave` off their edges: as
/// far as the foot of the sloped wall is inside. The wall is nearer to the
/// edge at every height above the floor, so an end mill never touches it.
fn floor_of(input: &StrategyInput, f: FlatOf) -> Result<Shape, CamError> {
    let own = |d: Vec<Diagnostic>| {
        let on = |mut d: Diagnostic| {
            d.toolpath = Some(input.toolpath.id.clone());
            d
        };
        CamError::Invalid(d.into_iter().map(on).collect())
    };
    let c = carving(&StrategyInput {
        toolpath: f.toolpath,
        tool: f.tool,
        ..*input
    });
    let c = c.map_err(|e| match e {
        CamError::Invalid(d) => own(d),
        e => e,
    })?;
    let Some(w) = Walls::of_input(input) else {
        return Err(CamError::Unavailable("engrave needs a V tool".into()));
    };
    let mut prep = prepare(input, c.selection).map_err(|e| match e {
        CamError::Invalid(d) => own(d),
        e => e,
    })?;
    if prep.params.passes.stock_to_leave < w.foot() - 1e-9 {
        return Err(CamError::Unavailable(
            "clearing a flat area up to the edge of its shape".into(),
        ));
    }
    // The toolpath of the V tool has the settings, and gives these.
    prep.warnings.clear();
    let mut pockets = Vec::new();
    for (top, r) in c.shapes {
        if !w.floor(&r).is_empty() {
            pockets.push(Pocket {
                steps: vec![(top - w.limit, r)],
            });
        }
    }
    Ok(Shape {
        prep,
        pockets,
        boundary: None,
        tol: c.tol,
    })
}

fn shape(input: &StrategyInput) -> Result<Shape, CamError> {
    if let Some(f) = input.flat_of {
        return floor_of(input, f);
    }
    let tp = input.toolpath;
    let fail = |d: Vec<Diagnostic>| CamError::Invalid(tag(d, tp));
    let r0 = resolve(&tp.params, input.tool, input.material);
    let tol = r0.passes.machining_tolerance.max(1e-4);
    let g = input.geometry;
    let join = g.tol_model().max(1e-5);
    let curves = curve_pieces(
        g,
        &r0.geometry.drive_curves,
        tol / 4.0,
        "geometry.drive_curves",
    )
    .map_err(|d| fail(vec![d]))?;
    let chains = chain_pieces(curves.clone(), join);
    let floors = floor_regions(
        g,
        &r0.geometry.drive_faces,
        &r0.geometry.excluded_faces,
        tol / 4.0,
    )
    .map_err(|d| fail(vec![d]))?;
    let mut sel = selection_z(&chains);
    for (_, z) in &floors {
        sel = Some(match sel {
            None => (z.lo, z.hi),
            Some((lo, hi)) => (lo.min(z.lo), hi.max(z.hi)),
        });
    }
    let prep = prepare(input, sel).map_err(|e| match e {
        CamError::Invalid(d) => fail(d),
        e => e,
    })?;
    let mut diags = prep.warnings.clone();
    let p = &prep.params;
    let h = prep.heights;
    let mut errors = Vec::new();
    errors.extend(crossing(&chains, 0.5 * tol));
    let outer = outer_chains(&chains, 0.5 * tol);
    errors.extend(uneven(input, p, Depth::Bottom, outer, &curves, &[]));
    for ch in &chains {
        if !ch.path.closed {
            errors.push(Diagnostic::error(
                "cam.pocket_2d.region.open",
                format!(
                    "a drive chain is not closed and cannot bound a pocket: it stops at {}",
                    places(&[ch.stop()])
                ),
            ));
        } else if ch.self_intersects() {
            errors.push(Diagnostic::error(
                "cam.geometry.chain_self_intersects",
                "a drive chain intersects itself",
            ));
        }
    }
    let boundary = match boundary_region(input, p, tol) {
        Ok(b) => b,
        Err(d) => {
            errors.extend(d);
            None
        }
    };
    if !errors.is_empty() {
        diags.extend(errors);
        return Err(fail(diags));
    }
    let pockets = pockets(input, p, h.top, &chains, floors, tol).map_err(|d| {
        diags.push(d);
        fail(std::mem::take(&mut diags))
    })?;
    Ok(Shape {
        prep,
        pockets,
        boundary,
        tol,
    })
}

/// Whether the area `a` is in `wall`, one of the areas that do not touch and
/// hold all of `a` or nothing.
fn lies_in(a: &Region2, wall: &Region2) -> bool {
    let p = a.loops.first().and_then(|l| l.segs().next());
    p.is_some_and(|s| wall.contains(s.point_at(0.5)) != Inside::Out)
}

/// The warning that there is stock above the top height of the pocket, which
/// no earlier toolpath took away: the tool, which stays `off` the walls, goes
/// through it. A layer on the walls of up to a tenth of the tool, as roughing
/// leaves it, does not count.
fn not_cleared(
    input: &StrategyInput,
    pockets: &[Pocket],
    off: f64,
    top: f64,
    tol: f64,
) -> Option<Diagnostic> {
    let st = (input.in_process).filter(|s| s.frame == StockFrame::Planar)?;
    let tol = st.rest_tolerance(tol);
    if top + 2.0 * tol >= st.highest()? {
        return None;
    }
    let above = st.above(rest_level(top, tol));
    let thin = input.tool.diameter / 10.0;
    let there = |k: &Pocket| {
        k.steps.first().is_some_and(|(_, c)| {
            // Not in the corners, where the tool does not go either.
            let r = input.tool.radius();
            let cut = |off: f64| c.offset(-(r + off)).offset(r);
            // Past the layer, or in a slot that has no room past it.
            !rest_material(&above, &cut(off + thin), tol).is_empty()
                || !above.intersect(&cut(off)).offset(-thin).is_empty()
        })
    };
    pockets.iter().any(there).then(|| {
        Diagnostic::warning(
            "cam.pocket_2d.start_not_cleared",
            format!(
                "material above the start depth, Z {top:.3}, is not cleared by an earlier \
                 toolpath: the tool goes through it"
            ),
        )
        .at("heights.top")
    })
}

/// How near a tool comes to the walls: its radius, and what it leaves on
/// them, mm.
#[derive(Copy, Clone, PartialEq, Debug)]
pub struct Reach {
    pub radius: f64,
    pub leave: f64,
}

/// What none of the tools `reach` gets out of a pocket that is wanted
/// `leave` from its walls: the places, and the area with its thin ends. A
/// place counts when material stands more than `least` off all that the
/// tools reach.
///
/// # Errors
/// The regions could not be calculated.
fn unreached(
    clear: &Region2,
    leave: f64,
    reach: &[Reach],
    least: f64,
) -> Result<(Region2, Region2), RegionFailure> {
    let goal = clear.try_offset(-leave)?;
    let mut core = goal.clone();
    for t in reach {
        let got = clear.try_offset(-(t.radius + t.leave))?;
        if !got.is_empty() {
            core = core.try_subtract(&got.try_offset(t.radius + least)?)?;
        }
    }
    if core.is_empty() {
        return Ok((Region2::empty(), Region2::empty()));
    }
    // Back out to the tools, for the size.
    let all = core.try_offset(least)?.try_intersect(&goal)?;
    Ok((core, all))
}

/// The message about what is left in the corners and narrow places of the
/// pockets of `input` after tools that reach `reach`. It is worked out from
/// the curves, not from the simulation, and takes the tools as flat. Material
/// that is gone by then, as the stock of `input` has it, does not count, and
/// neither does what the machining boundary keeps the tools from.
pub fn pocket_left(input: &StrategyInput, reach: &[Reach]) -> Vec<Diagnostic> {
    let found = catch_quiet(|| -> Result<Option<Diagnostic>, RegionFailure> {
        // Its errors are those of the toolpath.
        let Ok(s) = shape(input) else {
            return Ok(None);
        };
        left_in(input, &s, reach)
    });
    match found {
        Ok(Ok(d)) => tag(d.into_iter().collect(), input.toolpath),
        Err(e) if e.is::<crate::Cancelled>() => std::panic::resume_unwind(e),
        // The toolpath itself is good without it.
        Ok(Err(_)) | Err(_) => tag(
            vec![Diagnostic::warning(
                "cam.pocket_2d.left_unknown",
                "it could not be worked out whether the smallest tool reaches everywhere: look at \
                 the corners in the simulation",
            )],
            input.toolpath,
        ),
    }
}

fn left_in(
    input: &StrategyInput,
    s: &Shape,
    reach: &[Reach],
) -> Result<Option<Diagnostic>, RegionFailure> {
    let p = &s.prep.params;
    let least = 2.0 * s.tol.max(input.geometry.tol_model());
    // A layer that no pass takes off the wall has a message of its own.
    let pk = p.pocket();
    let layer = pk
        .filter(|k| k.wall_pass == Some(WallPass::None))
        .map_or(0.0, |k| k.wall_allowance);
    let leave = p.passes.stock_to_leave + layer;
    let stock = (input.in_process).filter(|st| st.frame == StockFrame::Planar);
    let mut cores = Region2::empty();
    let mut all = Region2::empty();
    // The places with their size, the largest first.
    let mut at: Vec<(f64, Point3)> = Vec::new();
    for (z, clear) in s.pockets.iter().flat_map(|k| &k.steps) {
        let (mut core, mut left) = unreached(clear, leave, reach, least)?;
        if let (Some(b), Some(bp)) = (&s.boundary, &p.geometry.boundary) {
            let within = |r: Region2| match bp.side {
                BoundarySide::Inside => r.try_intersect(b),
                BoundarySide::Outside => r.try_subtract(b),
            };
            (core, left) = (within(core)?, within(left)?);
        }
        if let Some(st) = stock {
            let tol = st.rest_tolerance(s.tol);
            let bottom = z + p.passes.stock_to_leave_axial;
            let there = st.between(rest_level(bottom, tol), s.prep.heights.top);
            // Without the slivers of the stock beside each cut.
            core = core.try_intersect(&there)?.try_offset(-tol)?;
            left = left
                .try_intersect(&there)?
                .try_intersect(&core.try_offset(tol + least)?)?;
        }
        let real = |a: &Region2| a.area() > 0.1 * least * least;
        let mut kept = Region2::empty();
        for a in areas(&core).into_iter().filter(real) {
            at.push((a.area(), {
                let c = inside(&a);
                Point3::new(c.x(), c.y(), *z)
            }));
            kept.loops.extend(a.loops);
        }
        if kept.is_empty() {
            continue;
        }
        let join = |a: Region2, b: &Region2| match a.is_empty() {
            true => Ok(b.clone()),
            false => a.try_union(b),
        };
        cores = join(cores, &kept)?;
        all = join(all, &left)?;
    }
    if cores.is_empty() {
        return Ok(None);
    }
    at.sort_by(|a, b| b.0.total_cmp(&a.0));
    let n = areas(&cores).len();
    let mut seen: Vec<Point3> = Vec::new();
    for (_, p) in at {
        // The same corner of a deeper floor.
        let same = |q: &Point3| (q.x() - p.x()).abs() + (q.y() - p.y()).abs() < least;
        if !seen.iter().any(same) {
            seen.push(p);
        }
    }
    let least = reach.iter().map(|t| t.radius).fold(f64::INFINITY, f64::min);
    let how = if n == 1 { "place" } else { "places" };
    let d = Diagnostic::warning(
        "cam.pocket_2d.left",
        format!(
            "{:.2} mm² is left in {n} {how}: the smallest tool, {} mm, does not reach {}",
            all.area(),
            2.0 * least,
            places(&seen)
        ),
    );
    let at = seen.iter().map(|p| [p.x(), p.y(), p.z()]).collect();
    Ok(Some(d.with_places(at)))
}

/// A point in the area `a`: in the middle of the widest piece half way up.
pub(super) fn inside(a: &Region2) -> Point2 {
    let (lo, hi) = a.bbox();
    let mid = lo + (hi - lo) * 0.5;
    let on = a.clip_line(mid, Vec2::new(1.0, 0.0));
    let widest = on.iter().max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
    widest.map_or(mid, |(t0, t1)| mid + Vec2::new(0.5 * (t0 + t1), 0.0))
}

/// The passes of one area `a` of the tool-centre region at one level,
/// before Z: offset rings or a raster with a final contour (D15 §4.1). The
/// way round the area is first or last, or left out, as `wall_pass` says.
/// `wide` is the diameter of the tool.
pub(crate) fn area_passes(
    a: &Region2,
    pk: &Pocket2dParams,
    stepover: f64,
    wide: f64,
    layout: PassLayout,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Passes {
    let climb = pk.direction == CutDirection::Climb;
    let orient = |l: &Loop2| {
        let path = Path2::from_loop(l);
        if climb { path } else { path.reversed() }
    };
    let place = pk.wall_pass.unwrap_or(match (pk.pattern, pk.offset_order) {
        (Pattern::Offset, OffsetOrder::OutsideIn) => WallPass::First,
        _ => WallPass::Last,
    });
    match pk.pattern {
        Pattern::Offset => Passes::rings(
            &rings(a, stepover, tol, mon),
            orient,
            pk.offset_order == OffsetOrder::InsideOut,
            place,
        ),
        Pattern::Raster => {
            let ang = pk.pass_angle_deg.to_radians();
            let (sn, cs) = libm::sincos(ang);
            let u = Vec2::new(cs, sn);
            let n = Vec2::new(-sn, cs);
            let (lo, hi) = a.support(n);
            let pos = match layout {
                PassLayout::Even => layout_even(lo, hi, stepover),
                PassLayout::FixedFromEdge => layout_fixed(lo, hi, stepover),
            };
            let line = |off: f64| {
                crate::monitor::check(mon);
                let o = Point2::new(n.x() * off, n.y() * off);
                let on = a.clip_line(o, u).into_iter();
                let pieces = on.filter(|(t0, t1)| t1 - t0 > tol).map(|(t0, t1)| {
                    let path = Path2::open(vec![Seg2 {
                        a: o + u * t0,
                        b: o + u * t1,
                        bulge: 0.0,
                    }]);
                    (t0, t1, path)
                });
                order::Line {
                    off,
                    pieces: pieces.collect(),
                }
            };
            let lines = pos.into_iter().map(line).collect();
            let wall = a.loops.iter().map(orient).collect();
            Passes::lines(lines, wide, wall, place)
        }
    }
}

/// Whether [`offset_rings`] stopped before it had covered the region.
pub(super) fn rings_end(rings: &[Vec<Loop2>]) -> bool {
    rings.len() >= MAX_RINGS
}

/// Offset rings of the tool-centre region `a`, outermost first: those of
/// [`rings`], the loops between two rings after the outer one of them.
pub(super) fn offset_rings(
    a: &Region2,
    s: f64,
    tol: f64,
    mon: Option<&dyn crate::Monitor>,
) -> Vec<Vec<Loop2>> {
    let mut out = Vec::new();
    for r in rings(a, s, tol, mon) {
        out.push(r.region.loops);
        if !r.extra.is_empty() {
            out.push(r.extra);
        }
    }
    out
}

/// One of the offset rings of a region.
#[derive(Debug)]
struct Ring {
    /// What is left of the region at this offset.
    region: Region2,
    /// The same half a stepover further in, and which of its loops are passes.
    half: Region2,
    extra: Vec<Loop2>,
}

type Rings = Vec<Ring>;

/// Offset rings of the tool-centre region `a`, outermost first: rings at
/// −k·s until the region is empty (D09 §2.2). Where a part of the region
/// runs out less than a stepover inside ring k (a thin band, or the
/// middle), the loops of the ring at −(k + ½)·s that pass through that part
/// are added after ring k, so no point is more than s/2 from a pass
/// (D08 §11 stepover test).
fn rings(a: &Region2, s: f64, tol: f64, mon: Option<&dyn crate::Monitor>) -> Rings {
    let mut levels = vec![a.clone()];
    // Each ring is offset from `a` itself, so several are made at once.
    'all: while levels.len() < MAX_RINGS && !a.is_empty() {
        let first = levels.len();
        let next: Vec<Result<Region2, RegionFailure>> = (first..first + AT_ONCE)
            .into_par_iter()
            .map(|k| {
                crate::monitor::check(mon);
                a.try_offset(-(k as f64) * s)
            })
            .collect();
        for r in next {
            let r = r.unwrap_or_else(|e| e.raise());
            if r.is_empty() || levels.len() == MAX_RINGS {
                break 'all;
            }
            levels.push(r);
        }
    }
    let extra = |k: usize| -> Result<(Region2, Vec<Loop2>), RegionFailure> {
        crate::monitor::check(mon);
        let half = levels[k].try_offset(-0.5 * s)?;
        if half.is_empty() {
            return Ok((half, Vec::new()));
        }
        let left = match levels.get(k + 1) {
            Some(next) => half.try_subtract(&next.try_offset(0.5 * s + 1e-6)?)?,
            None => half.clone(),
        };
        if left.area().abs() <= tol * s {
            return Ok((half, Vec::new()));
        }
        let passes = |l: &&Loop2| {
            l.segs()
                .any(|sg| left.contains(sg.point_at(0.5)) != Inside::Out)
        };
        let extra = half.loops.iter().filter(passes).cloned().collect();
        Ok((half, extra))
    };
    let extras: Vec<_> = (0..levels.len()).into_par_iter().map(extra).collect();
    let all = levels.iter().cloned().zip(extras);
    all.map(|(region, extra)| {
        let (half, extra) = extra.unwrap_or_else(|e| e.raise());
        Ring {
            region,
            half,
            extra,
        }
    })
    .collect()
}
